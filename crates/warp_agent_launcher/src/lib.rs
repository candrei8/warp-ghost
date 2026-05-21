//! Multi-agent launcher — Rust port of GhostShell's swarm launcher core.
//!
//! Scope: launch N CLI agents (claude/gemini/codex) in parallel PTYs, track them
//! in a registry, write to / read from each one. Standalone crate, no UI, no
//! coupling to the Warp terminal binary.
//!
//! Architecture mapping from GhostShell:
//!
//! | GhostShell (Electron/TS)       | This crate (Rust)              |
//! |--------------------------------|--------------------------------|
//! | `electron/pty-manager.ts`      | `pty_pool::PtyPool`            |
//! | `src/stores/agentStore.ts`     | `agent_registry::AgentRegistry`|
//! | `src/lib/providers.ts`         | `providers`                    |
//! | `src/hooks/useAgent.ts`        | `launcher::Launcher`           |
//!
//! See `specs/agent-launcher.md` at the workspace root for the full design doc.

pub mod agent_registry;
pub mod launcher;
pub mod providers;
pub mod pty_pool;

pub use agent_registry::{AgentId, AgentInfo, AgentRegistry, AgentStatus};
pub use launcher::{AgentEvent, AgentSpec, Launcher, LauncherError};
pub use providers::{
    build_launch_command, ClaudeConfig, CodexConfig, GeminiConfig, Provider, ProviderConfig,
};
pub use pty_pool::{PtyHandle, PtyPool, PtyPoolError};
