//! `warp-agents` — CLI to launch and supervise N agent CLIs in parallel.
//!
//! This binary is the standalone face of the launcher crate. It does not link
//! against any other Warp crate and does not touch the `warp` terminal binary.
//!
//! Usage examples:
//!
//! ```bash
//! # Launch two agents from a JSON spec file
//! warp-agents launch --spec agents.json
//!
//! # Launch one quick claude agent on the current dir
//! warp-agents one --provider claude --name backend --cwd .
//! ```
//!
//! Spec file format (array of agents):
//!
//! ```json
//! [
//!   {
//!     "name": "frontend",
//!     "cwd": "/path/to/repo",
//!     "provider_config": { "provider": "claude", "system_prompt": "..." }
//!   },
//!   { "name": "backend", "cwd": "/path/to/repo", "provider_config": { "provider": "gemini", "model": "gemini-2.5-pro" } }
//! ]
//! ```

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use clap::{Args, Parser, Subcommand};
use serde::Deserialize;
use warp_agent_launcher::{
    AgentEvent, AgentSpec, ClaudeConfig, CodexConfig, GeminiConfig, Launcher, Provider,
    ProviderConfig,
};

#[derive(Parser)]
#[command(name = "warp-agents")]
#[command(about = "Launch N CLI agents (claude/gemini/codex) in parallel PTYs.", long_about = None)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Launch a single agent and stream its output until it exits.
    One(OneArgs),
    /// Launch many agents from a JSON spec file.
    Launch(LaunchArgs),
}

#[derive(Args)]
struct OneArgs {
    #[arg(long)]
    provider: String,
    #[arg(long, default_value = "agent")]
    name: String,
    #[arg(long, default_value = ".")]
    cwd: String,
    /// System prompt (claude only). Ignored if provider != claude.
    #[arg(long)]
    system_prompt: Option<String>,
    /// Comma-separated allowed tools (claude only).
    #[arg(long)]
    allowed_tools: Option<String>,
    /// Skip claude permission prompts (-> --dangerously-skip-permissions).
    #[arg(long)]
    dangerously_skip_permissions: bool,
    /// Gemini model id (gemini only).
    #[arg(long)]
    model: Option<String>,
    /// Codex full-auto (codex only).
    #[arg(long)]
    full_auto: bool,
}

#[derive(Args)]
struct LaunchArgs {
    /// JSON spec file. See `warp-agents help launch` for format.
    #[arg(long)]
    spec: PathBuf,
}

#[derive(Debug, Deserialize)]
struct SpecEntry {
    name: String,
    cwd: String,
    provider_config: ProviderConfig,
    #[serde(default)]
    template_id: Option<String>,
    #[serde(default = "default_cols")]
    cols: u16,
    #[serde(default = "default_rows")]
    rows: u16,
    #[serde(default)]
    resume: bool,
}

fn default_cols() -> u16 {
    120
}
fn default_rows() -> u16 {
    32
}

impl From<SpecEntry> for AgentSpec {
    fn from(e: SpecEntry) -> Self {
        AgentSpec {
            name: e.name,
            cwd: e.cwd,
            provider_config: e.provider_config,
            template_id: e.template_id,
            cols: e.cols,
            rows: e.rows,
            env: Default::default(),
            resume: e.resume,
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Command::One(args) => run_one(args),
        Command::Launch(args) => run_many(args),
    }
}

fn run_one(args: OneArgs) -> Result<()> {
    let provider = Provider::parse(&args.provider)
        .ok_or_else(|| anyhow!("unknown provider `{}` (expected claude/gemini/codex)", args.provider))?;

    let provider_config = match provider {
        Provider::Claude => ProviderConfig::Claude(ClaudeConfig {
            system_prompt: args.system_prompt,
            allowed_tools: args
                .allowed_tools
                .map(|s| s.split(',').map(|x| x.trim().to_string()).collect())
                .unwrap_or_default(),
            dangerously_skip_permissions: args.dangerously_skip_permissions,
            ..Default::default()
        }),
        Provider::Gemini => ProviderConfig::Gemini(GeminiConfig {
            model: args.model,
            ..Default::default()
        }),
        Provider::Codex => ProviderConfig::Codex(CodexConfig {
            full_auto: args.full_auto,
            ..Default::default()
        }),
    };

    let launcher = Launcher::new();
    let events = launcher.subscribe();

    let spec = AgentSpec::new(args.name.clone(), provider_config, args.cwd.clone());
    let id = launcher
        .spawn_agent(spec)
        .with_context(|| format!("spawning agent {}", args.name))?;

    eprintln!("[warp-agents] spawned {} ({}) id={}", args.name, provider.label(), id);

    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut exited = false;

    while !exited {
        match events.recv_timeout(Duration::from_millis(500)) {
            Ok(AgentEvent::Data { bytes, .. }) => {
                out.write_all(&bytes)?;
                out.flush()?;
            }
            Ok(AgentEvent::Exited { status, .. }) => {
                eprintln!("\n[warp-agents] {} exited status={}", args.name, status);
                exited = true;
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                if !launcher.registry().get(&id).is_some() {
                    exited = true;
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }

    Ok(())
}

fn run_many(args: LaunchArgs) -> Result<()> {
    let raw = fs::read_to_string(&args.spec)
        .with_context(|| format!("reading spec {}", args.spec.display()))?;
    let entries: Vec<SpecEntry> = serde_json::from_str(&raw).context("parsing spec JSON")?;

    if entries.is_empty() {
        return Err(anyhow!("spec file is empty"));
    }

    let launcher = Launcher::new();
    let events = launcher.subscribe();

    let mut ids = Vec::new();
    for entry in entries {
        let name = entry.name.clone();
        let provider = entry.provider_config.provider();
        let spec: AgentSpec = entry.into();
        match launcher.spawn_agent(spec) {
            Ok(id) => {
                eprintln!("[warp-agents] + {} ({}) id={}", name, provider.label(), id);
                ids.push((id, name));
            }
            Err(e) => eprintln!("[warp-agents] ! failed to spawn {}: {}", name, e),
        }
    }

    if ids.is_empty() {
        return Err(anyhow!("no agents launched"));
    }

    println!(
        "[warp-agents] {} agent(s) running. Type 'send <agent-prefix> <text>' to interact, 'list', 'quit'.",
        ids.len()
    );

    // Pump events on a background thread, prefix each line with the agent name.
    let id_to_name: std::collections::HashMap<_, _> = ids
        .iter()
        .map(|(id, n)| (id.clone(), n.clone()))
        .collect();
    let pump = thread::Builder::new()
        .name("warp-agents-pump".into())
        .spawn(move || pump_events(events, id_to_name))
        .expect("pump thread");

    // Simple REPL for interaction.
    let stdin = io::stdin();
    let lines = stdin.lock().lines();
    for line in lines {
        let Ok(line) = line else { break };
        let trimmed = line.trim();
        if trimmed == "quit" || trimmed == "exit" {
            break;
        }
        if trimmed == "list" {
            for (id, name) in &ids {
                let alive = launcher.registry().get(id).is_some();
                println!("  {}\t{}\t{}", &id.as_str()[..8], name, if alive { "alive" } else { "gone" });
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("send ") {
            let mut parts = rest.splitn(2, ' ');
            let Some(prefix) = parts.next() else { continue };
            let Some(text) = parts.next() else { continue };
            if let Some((id, _)) = ids.iter().find(|(id, n)| id.as_str().starts_with(prefix) || n == prefix) {
                if let Err(e) = launcher.send_line(id, text) {
                    eprintln!("[warp-agents] write error: {}", e);
                }
            } else {
                eprintln!("[warp-agents] no agent matches '{}'", prefix);
            }
            continue;
        }
        eprintln!("[warp-agents] commands: list | send <agent> <text> | quit");
    }

    launcher.shutdown();
    drop(pump); // pump thread will exit when channel drops
    Ok(())
}

fn pump_events(
    events: crossbeam_channel::Receiver<AgentEvent>,
    names: std::collections::HashMap<warp_agent_launcher::AgentId, String>,
) {
    let stdout = io::stdout();
    while let Ok(event) = events.recv() {
        let mut out = stdout.lock();
        match event {
            AgentEvent::Data { agent, bytes } => {
                let name = names.get(&agent).cloned().unwrap_or_else(|| agent.to_string());
                // Prefix each line with the agent name so concurrent outputs are legible.
                for chunk in bytes.split(|b| *b == b'\n') {
                    if chunk.is_empty() {
                        continue;
                    }
                    let _ = writeln!(out, "[{}] {}", name, String::from_utf8_lossy(chunk));
                }
            }
            AgentEvent::Exited { agent, status } => {
                let name = names.get(&agent).cloned().unwrap_or_else(|| agent.to_string());
                let _ = writeln!(out, "[{}] (exited status={})", name, status);
            }
        }
    }
}
