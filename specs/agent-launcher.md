# Agent Launcher — architecture spec

Multi-agent launcher ported from [GhostShell](https://github.com/GhostShell)'s
swarm system. This document explains the architecture lifted from GhostShell
and how it maps to the new Rust crate `warp_agent_launcher`, without changing
any existing Warp code.

## Goal

> *"Solo la arquitectura para lanzar varios agentes a la vez sin cambiar nada más"*

A reusable, stack-isolated way to run N CLI agents (`claude`, `gemini`,
`codex`) in parallel, with a unified API to spawn / write / read / kill. No
mission planner, no debrief, no conflict matrix, no knowledge graph — those
~40 `swarm-*` modules in GhostShell are out of scope.

## Constraint

**Do not modify any existing Warp code.** Specifically:

| Path                                  | Touched? |
|---------------------------------------|----------|
| `app/`                                | ❌ never  |
| `crates/warp_terminal/`               | ❌ never  |
| `crates/ai/`                          | ❌ never  |
| `crates/warpui*`                      | ❌ never  |
| `Cargo.toml` (workspace root)         | ❌ never  |
| `crates/warp_agent_launcher/` (new)   | ✅ new    |
| `specs/agent-launcher.md` (this doc)  | ✅ new    |

The new crate is auto-discovered by `members = ["crates/*"]` but is **not in
`default-members`** and is **not referenced from `app/`**, so the default
`cargo build` of the `warp` binary is bit-for-bit unchanged.

## What GhostShell actually does

Strip the swarm orchestration away and the launcher core is just five pieces:

```
┌─────────────────────────────────────────────────────────────────┐
│                  RENDERER (React + Zustand)                      │
│                                                                  │
│   useAgent.ts ──── createAgent / createAgentGroup / restart      │
│        │                                                          │
│        ▼                                                          │
│   agentStore.ts  ─ flat list { id, name, provider, status }      │
│                                                                  │
│   providers.ts   ─ buildLaunchCommand(agent, resume) → "claude…" │
└────────────────────────────────────┬─────────────────────────────┘
                                     │ IPC (pty:create / pty:write /
                                     │      pty:data:${id} / pty:exit:${id})
┌────────────────────────────────────▼─────────────────────────────┐
│                  MAIN PROCESS (Electron, Node)                    │
│                                                                  │
│   pty-manager.ts ─ Map<id, IPty> via node-pty                    │
│                    spawn / write / resize / kill / killAll       │
└──────────────────────────────────────────────────────────────────┘
```

### Key invariants

1. **1 agent = 1 PTY = 1 CLI process.** Always. The "swarm" layer is a
   coordinator that *uses* this — but `createAgent` itself just spawns one PTY
   and registers metadata.
2. **The renderer owns metadata; the main process owns PTYs.** They communicate
   via IPC: text in, text out, plus lifecycle events.
3. **Per-id event channels** (`pty:data:${id}`, `pty:exit:${id}`) so multiple
   agents don't trample each other's streams.
4. **The command is built from a `Provider` + `Config` pair.** Each provider
   (Claude / Gemini / Codex) has its own config struct and its own flag rules
   (e.g. Codex uses `resume --last`, Claude uses `--continue`).

### Things deliberately excluded

These are GhostShell-isms that solve problems unrelated to "launch N agents":

- `swarm-orchestrator.ts`, `mission-planner.ts`, `swarm-debrief-orchestrator.ts`
- `swarm-conflict-detector.ts`, `swarm-file-lock-manager.ts`
- `swarm-knowledge-graph.ts`, `swarm-ci-runner.ts`, `swarm-self-heal.ts`
- All `Swarm*.tsx` UI components
- Persisted agent state across app restarts (GhostShell intentionally clears it)

## Rust port — `crates/warp_agent_launcher/`

### Module mapping

| GhostShell (TS)                | This crate (Rust)                  |
|--------------------------------|------------------------------------|
| `electron/pty-manager.ts`      | `src/pty_pool.rs`                  |
| `src/stores/agentStore.ts`     | `src/agent_registry.rs`            |
| `src/lib/providers.ts`         | `src/providers.rs`                 |
| `src/lib/agent-templates.ts`   | (caller-provided; see below)       |
| `src/hooks/useAgent.ts`        | `src/launcher.rs`                  |
| IPC channel `pty:data:${id}`   | `crossbeam-channel::Receiver<AgentEvent>` |
| Electron renderer (UI)         | (out of scope; see below)          |

### Threading model

GhostShell's renderer is single-threaded JS plus async IPC. The Rust port uses
plain threads — one reader thread per PTY, plus one event-forwarder thread —
because there's no GUI runtime to integrate with at this layer. A consumer
that needs Tokio can wrap the `Receiver` in a `tokio::sync::mpsc` bridge.

```
┌────────────────────────────────────────────────────────────────┐
│                          Launcher                               │
│                                                                 │
│   spawn_agent(spec) ──► AgentRegistry.add(info)                 │
│                    ──► PtyPool.spawn(id, opts)                  │
│                          │                                       │
│                          ▼                                       │
│                    portable_pty::openpty + spawn_command         │
│                          │                                       │
│                          ▼                                       │
│              ┌──── reader thread per agent ────┐                │
│              │ loop { read(master); send Data }│                │
│              │ on EOF: child.wait; send Exit   │                │
│              └─────────────────────────────────┘                │
│                          │                                       │
│                          ▼                                       │
│   crossbeam::Sender<PtyEvent> ──► forwarder thread              │
│                          │                                       │
│                          ▼                                       │
│         subscribers: Vec<Sender<AgentEvent>>  (fan-out)         │
└────────────────────────────────────────────────────────────────┘
```

### Public API surface

```rust
let launcher = Launcher::new();
let events: Receiver<AgentEvent> = launcher.subscribe();

let id = launcher.spawn_agent(AgentSpec::new(
    "backend",
    ProviderConfig::Claude(ClaudeConfig {
        system_prompt: Some("you are a backend dev".into()),
        allowed_tools: vec!["Edit".into(), "Read".into()],
        ..Default::default()
    }),
    ".",
))?;

launcher.send_line(&id, "explain the auth flow")?;
launcher.resize(&id, 132, 40);
launcher.stop(&id);    // kill PTY, keep registry entry
launcher.delete(&id);  // kill PTY, drop entry
```

The five public types are `Launcher`, `AgentSpec`, `AgentEvent`,
`ProviderConfig` (Claude / Gemini / Codex variants), and `AgentId`.

### Templates

GhostShell's `agent-templates.ts` ships 13 hardcoded personas (Frontend Dev,
Backend Dev, Code Reviewer, …). We deliberately don't ship them here — they
are a *consumer* concern. A consumer either:

- Hardcodes a `Vec<AgentTemplate>` of its own with `ClaudeConfig` presets, or
- Loads them from JSON / its own settings store.

Keeping templates out keeps the launcher domain-agnostic.

## Security parity

The TS pty-manager filters dangerous env vars (`LD_PRELOAD`, `NODE_OPTIONS`,
`DYLD_INSERT_LIBRARIES`, …) before merging caller-provided env. The Rust
port uses the exact same allowlist (`pty_pool::is_dangerous_env_key`).

## How this stays out of Warp's way

- **No new workspace dependencies.** The new crate uses `portable-pty`,
  `crossbeam-channel`, `clap`, etc., none of which Warp itself depends on.
  Feature unification can't downstream into `app/` because `app/` has no
  path to this crate in its dep graph.
- **Not in `default-members`.** A bare `cargo build` ignores it.
- **No FFI, no shared statics, no global state.** Each `Launcher` is
  self-contained. Safe to embed inside Warp later (or never).

## Next steps if you ever want it inside Warp

This spec stops at the binary-and-library boundary on purpose. If, later, you
decide to surface the launcher in Warp's UI itself, the integration would look
like:

1. Add `warp_agent_launcher = { path = "../warp_agent_launcher" }` to
   `crates/warpui_extras/Cargo.toml` (or wherever the agent panel would live).
2. Build a `warpui` panel that holds an `Arc<Launcher>` and subscribes to
   `AgentEvent` to drive an `alacritty_terminal::Term` per agent.
3. Wire the keybindings / command palette to `spawn_agent`.

None of that is needed today.
