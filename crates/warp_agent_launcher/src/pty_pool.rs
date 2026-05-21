//! PTY pool holding N live PTYs in parallel — Rust port of GhostShell's
//! `electron/pty-manager.ts`.
//!
//! Each spawned agent gets:
//! - a master/slave pair from `portable-pty`
//! - a child process attached to the slave
//! - a reader thread that broadcasts every chunk on a `crossbeam-channel::Sender`
//!
//! The pool is the single owner of PTY masters and child handles, keyed by
//! agent id. Writes go through the pool; reads come out as `PtyEvent`s.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use crossbeam_channel::Sender;
use parking_lot::Mutex;
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use thiserror::Error;

use crate::agent_registry::AgentId;

#[derive(Debug, Error)]
pub enum PtyPoolError {
    #[error("agent {0} is not registered in the pty pool")]
    UnknownAgent(AgentId),
    #[error("failed to open pty: {0}")]
    OpenPty(String),
    #[error("failed to spawn child process: {0}")]
    SpawnChild(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub enum PtyEvent {
    /// New chunk of bytes from the agent. We intentionally don't try to decode
    /// as UTF-8 here — callers may want to feed it to a terminal emulator
    /// (xterm.js, alacritty_terminal, …) that expects raw bytes.
    Data { agent: AgentId, bytes: Vec<u8> },
    /// Child exited. After this event the agent slot is gone from the pool.
    Exit { agent: AgentId, status: i32 },
}

/// Spawn options for a single PTY. Mirrors GhostShell's `PtyOptions` plus
/// the program/args resolved by `providers::build_launch_command`.
#[derive(Debug, Clone)]
pub struct SpawnOptions {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub cols: u16,
    pub rows: u16,
    /// Extra env vars merged on top of the parent environment. Dangerous keys
    /// (LD_PRELOAD, DYLD_INSERT_LIBRARIES, NODE_OPTIONS, …) are filtered out —
    /// same shape of allowlist as GhostShell's pty-manager.
    pub env: HashMap<String, String>,
    /// Marker the spawned CLI can read (env var `WARP_AGENT_PROVIDER`).
    pub provider_label: String,
}

impl Default for SpawnOptions {
    fn default() -> Self {
        Self {
            program: String::new(),
            args: Vec::new(),
            cwd: ".".to_string(),
            cols: 120,
            rows: 32,
            env: HashMap::new(),
            provider_label: "AGENT".to_string(),
        }
    }
}

/// Handle returned by `PtyPool::spawn`. Mostly informational — write/kill go
/// through the pool because the master is owned there.
#[derive(Debug, Clone)]
pub struct PtyHandle {
    pub agent: AgentId,
    pub pid: Option<u32>,
}

struct PtySlot {
    master: Box<dyn MasterPty + Send>,
    /// Writer captured at spawn time. portable-pty's `take_writer` is one-shot
    /// on the Windows ConPTY backend, so we grab it once and reuse it.
    writer: Box<dyn Write + Send>,
    _reader_thread: JoinHandle<()>,
}

#[derive(Clone)]
pub struct PtyPool {
    slots: Arc<Mutex<HashMap<AgentId, PtySlot>>>,
    events: Sender<PtyEvent>,
}

impl PtyPool {
    /// Build a new pool. Subscribe to `events_rx` to receive data/exit
    /// notifications for every agent the pool owns.
    pub fn new() -> (Self, crossbeam_channel::Receiver<PtyEvent>) {
        let (tx, rx) = crossbeam_channel::unbounded();
        let pool = Self {
            slots: Arc::new(Mutex::new(HashMap::new())),
            events: tx,
        };
        (pool, rx)
    }

    /// Spawn a fresh PTY + child for `agent`. If `agent` already has a slot,
    /// the old one is killed first (GhostShell does the same in `create`).
    pub fn spawn(
        &self,
        agent: AgentId,
        options: SpawnOptions,
    ) -> Result<PtyHandle, PtyPoolError> {
        // Replace any existing slot for this agent.
        self.kill(&agent);

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: options.rows,
                cols: options.cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| PtyPoolError::OpenPty(e.to_string()))?;

        let mut cmd = CommandBuilder::new(&options.program);
        cmd.args(&options.args);
        cmd.cwd(&options.cwd);

        for (k, v) in safe_env_iter(&options.env) {
            cmd.env(k, v);
        }
        cmd.env("WARP_AGENT_PROVIDER", &options.provider_label);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("FORCE_COLOR", "1");

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| PtyPoolError::SpawnChild(e.to_string()))?;

        let pid = child.process_id();

        // We don't need the slave file descriptor in this process any longer;
        // dropping it ensures EOF is delivered to the child when the master closes.
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| PtyPoolError::OpenPty(format!("try_clone_reader: {e}")))?;

        let writer = pair
            .master
            .take_writer()
            .map_err(|e| PtyPoolError::OpenPty(format!("take_writer: {e}")))?;

        let events = self.events.clone();
        let slots_for_thread = Arc::clone(&self.slots);
        let agent_for_thread = agent.clone();

        let reader_thread = thread::Builder::new()
            .name(format!("warp-agent-reader-{}", agent.as_str()))
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break, // EOF — child closed pty
                        Ok(n) => {
                            let _ = events.send(PtyEvent::Data {
                                agent: agent_for_thread.clone(),
                                bytes: buf[..n].to_vec(),
                            });
                        }
                        Err(_) => break,
                    }
                }

                // Wait for the child to actually exit so we can publish status.
                let status = match child.wait() {
                    Ok(s) => {
                        if s.success() {
                            0
                        } else {
                            s.exit_code() as i32
                        }
                    }
                    Err(_) => -1,
                };

                slots_for_thread.lock().remove(&agent_for_thread);
                let _ = events.send(PtyEvent::Exit {
                    agent: agent_for_thread,
                    status,
                });
            })
            .map_err(PtyPoolError::Io)?;

        self.slots.lock().insert(
            agent.clone(),
            PtySlot {
                master: pair.master,
                writer,
                _reader_thread: reader_thread,
            },
        );

        Ok(PtyHandle { agent, pid })
    }

    /// Write bytes to the agent's stdin. Returns `Ok(())` even on no-op when the
    /// agent slot does not exist — same forgiving semantics as GhostShell's
    /// `PtyManager::write`.
    pub fn write(&self, agent: &AgentId, data: &[u8]) -> Result<(), PtyPoolError> {
        let mut guard = self.slots.lock();
        let Some(slot) = guard.get_mut(agent) else {
            return Ok(());
        };
        slot.writer.write_all(data)?;
        slot.writer.flush()?;
        Ok(())
    }

    pub fn resize(&self, agent: &AgentId, cols: u16, rows: u16) {
        if let Some(slot) = self.slots.lock().get(agent) {
            let _ = slot.master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    /// Drop the slot for `agent`, which closes the master pty and causes the
    /// child to receive HUP. The reader thread will then publish a final
    /// `Exit` event.
    pub fn kill(&self, agent: &AgentId) -> bool {
        self.slots.lock().remove(agent).is_some()
    }

    pub fn kill_all(&self) {
        self.slots.lock().clear();
    }

    pub fn is_alive(&self, agent: &AgentId) -> bool {
        self.slots.lock().contains_key(agent)
    }

    pub fn len(&self) -> usize {
        self.slots.lock().len()
    }
}

/// Filter env vars whose names would let a child library-inject into the agent's
/// process. Mirrors the `dangerousKeys` regex in `electron/pty-manager.ts`.
fn safe_env_iter<'a>(
    env: &'a HashMap<String, String>,
) -> impl Iterator<Item = (&'a String, &'a String)> {
    env.iter().filter(|(k, _)| !is_dangerous_env_key(k))
}

fn is_dangerous_env_key(key: &str) -> bool {
    let up = key.to_ascii_uppercase();
    matches!(
        up.as_str(),
        "LD_PRELOAD"
            | "LD_LIBRARY_PATH"
            | "DYLD_INSERT_LIBRARIES"
            | "DYLD_LIBRARY_PATH"
            | "PYTHONHOME"
            | "PYTHONPATH"
            | "NODE_OPTIONS"
            | "ELECTRON_RUN_AS_NODE"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_env_keys_are_filtered() {
        let mut env = HashMap::new();
        env.insert("LD_PRELOAD".into(), "/evil.so".into());
        env.insert("HOME".into(), "/home/user".into());
        env.insert("node_options".into(), "--inspect".into());

        let kept: Vec<_> = safe_env_iter(&env).map(|(k, _)| k.clone()).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0], "HOME");
    }
}
