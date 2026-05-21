//! Public launcher API — Rust port of `src/hooks/useAgent.ts`.
//!
//! This is the front door for embedders. It wires `PtyPool` (process layer)
//! to `AgentRegistry` (metadata layer) and forwards `PtyEvent`s as
//! `AgentEvent`s, decoupling consumers from the PTY mechanics.

use std::collections::HashMap;
use std::sync::Arc;
use std::thread;

use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;
use thiserror::Error;

use crate::agent_registry::{AgentId, AgentInfo, AgentRegistry, AgentStatus};
use crate::providers::{build_launch_command, ProviderConfig};
use crate::pty_pool::{PtyEvent, PtyPool, PtyPoolError, SpawnOptions};

#[derive(Debug, Error)]
pub enum LauncherError {
    #[error(transparent)]
    Pty(#[from] PtyPoolError),
}

/// Spec describing one agent the caller wants launched. The launcher turns this
/// into a registry entry plus a PTY-backed CLI process.
#[derive(Debug, Clone)]
pub struct AgentSpec {
    pub name: String,
    pub cwd: String,
    pub provider_config: ProviderConfig,
    /// Optional template label (e.g. "Frontend Dev") for the registry.
    pub template_id: Option<String>,
    /// Initial terminal size.
    pub cols: u16,
    pub rows: u16,
    /// Extra environment variables (dangerous keys filtered by the pool).
    pub env: HashMap<String, String>,
    /// `--continue`/`--resume` flag for the underlying CLI.
    pub resume: bool,
}

impl AgentSpec {
    pub fn new<S: Into<String>>(name: S, provider_config: ProviderConfig, cwd: S) -> Self {
        Self {
            name: name.into(),
            cwd: cwd.into(),
            provider_config,
            template_id: None,
            cols: 120,
            rows: 32,
            env: HashMap::new(),
            resume: false,
        }
    }
}

/// Event fan-out type. Same payload as `PtyEvent` plus an `Exited` mirror that
/// also updates registry status before reaching the subscriber.
#[derive(Debug, Clone)]
pub enum AgentEvent {
    Data { agent: AgentId, bytes: Vec<u8> },
    Exited { agent: AgentId, status: i32 },
}

/// Multi-agent launcher. Cheap to clone — internal state is `Arc`'d.
#[derive(Clone)]
pub struct Launcher {
    registry: AgentRegistry,
    pool: PtyPool,
    subscribers: Arc<Mutex<Vec<Sender<AgentEvent>>>>,
}

impl Launcher {
    pub fn new() -> Self {
        let (pool, pty_rx) = PtyPool::new();
        let registry = AgentRegistry::new();
        let subscribers: Arc<Mutex<Vec<Sender<AgentEvent>>>> = Arc::new(Mutex::new(Vec::new()));

        // Forwarder: PtyEvent -> AgentEvent, with registry updates on exit.
        let subs_for_thread = Arc::clone(&subscribers);
        let registry_for_thread = registry.clone();
        thread::Builder::new()
            .name("warp-agent-event-forwarder".into())
            .spawn(move || {
                forward_events(pty_rx, registry_for_thread, subs_for_thread);
            })
            .expect("event forwarder thread");

        Self {
            registry,
            pool,
            subscribers,
        }
    }

    /// Subscribe to all agent events. Returned receiver is fan-out — each
    /// subscriber gets every event.
    pub fn subscribe(&self) -> Receiver<AgentEvent> {
        let (tx, rx) = crossbeam_channel::unbounded();
        self.subscribers.lock().push(tx);
        rx
    }

    pub fn registry(&self) -> &AgentRegistry {
        &self.registry
    }

    /// Spawn one agent and register it.
    pub fn spawn_agent(&self, spec: AgentSpec) -> Result<AgentId, LauncherError> {
        let (program, args) = build_launch_command(&spec.provider_config, spec.resume);

        let provider = spec.provider_config.provider();
        let mut info = AgentInfo::new(spec.name.clone(), provider, spec.cwd.clone());
        info.template_id = spec.template_id.clone();
        let id = info.id.clone();
        self.registry.add(info);

        let opts = SpawnOptions {
            program,
            args,
            cwd: spec.cwd,
            cols: spec.cols,
            rows: spec.rows,
            env: spec.env,
            provider_label: provider.label().to_string(),
        };

        match self.pool.spawn(id.clone(), opts) {
            Ok(_handle) => {
                self.registry.set_status(&id, AgentStatus::Working);
                Ok(id)
            }
            Err(e) => {
                // Spawn failed — keep the registry consistent.
                self.registry.remove(&id);
                Err(LauncherError::Pty(e))
            }
        }
    }

    /// Spawn many agents in one call. Equivalent to GhostShell's
    /// `createAgentGroup`. Errors on individual agents are returned per-slot;
    /// the rest still launch.
    pub fn spawn_group(&self, specs: Vec<AgentSpec>) -> Vec<Result<AgentId, LauncherError>> {
        specs.into_iter().map(|s| self.spawn_agent(s)).collect()
    }

    /// Send raw bytes to an agent's stdin.
    pub fn write(&self, agent: &AgentId, data: &[u8]) -> Result<(), LauncherError> {
        Ok(self.pool.write(agent, data)?)
    }

    /// Convenience: write a UTF-8 string followed by a carriage return.
    pub fn send_line(&self, agent: &AgentId, line: &str) -> Result<(), LauncherError> {
        let mut buf = line.as_bytes().to_vec();
        buf.push(b'\r');
        self.write(agent, &buf)
    }

    pub fn resize(&self, agent: &AgentId, cols: u16, rows: u16) {
        self.pool.resize(agent, cols, rows);
    }

    /// Kill the PTY but keep the agent in the registry (status=Offline). Mirror
    /// of GhostShell's `stopAgent`.
    pub fn stop(&self, agent: &AgentId) {
        self.pool.kill(agent);
        self.registry.set_status(agent, AgentStatus::Offline);
    }

    /// Kill PTY and remove from registry. Mirror of `deleteAgent`.
    pub fn delete(&self, agent: &AgentId) {
        self.pool.kill(agent);
        self.registry.remove(agent);
    }

    /// Shutdown everything — kill all PTYs, clear registry.
    pub fn shutdown(&self) {
        self.pool.kill_all();
    }

    pub fn agent_count(&self) -> usize {
        self.pool.len()
    }
}

impl Default for Launcher {
    fn default() -> Self {
        Self::new()
    }
}

fn forward_events(
    pty_rx: Receiver<PtyEvent>,
    registry: AgentRegistry,
    subscribers: Arc<Mutex<Vec<Sender<AgentEvent>>>>,
) {
    while let Ok(event) = pty_rx.recv() {
        let outbound = match event {
            PtyEvent::Data { agent, bytes } => AgentEvent::Data { agent, bytes },
            PtyEvent::Exit { agent, status } => {
                registry.set_status(&agent, AgentStatus::Exited);
                AgentEvent::Exited { agent, status }
            }
        };

        // Prune subscribers whose receiver has been dropped.
        let mut guard = subscribers.lock();
        guard.retain(|tx| tx.send(outbound.clone()).is_ok());
    }
}
