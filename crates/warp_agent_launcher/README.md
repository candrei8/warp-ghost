# warp_agent_launcher

Multi-agent launcher ported from [GhostShell](https://github.com/GhostShell)'s swarm architecture. Runs N CLI agents (`claude`, `gemini`, `codex`) in parallel PTYs.

**Scope:** launcher only. No mission planner, no debrief, no knowledge graph, no UI. Just spawn → register → read/write → kill.

**Isolation guarantee:** this crate does **not** modify any other Warp crate, is **not** referenced from `app/`, and is **not** in the workspace `default-members`. It is invisible to the `warp` binary build.

## Layout

```
src/
  lib.rs              public re-exports
  pty_pool.rs         PtyPool: N live PTYs in parallel    ← electron/pty-manager.ts
  agent_registry.rs   AgentRegistry: metadata             ← src/stores/agentStore.ts
  providers.rs        Provider + build_launch_command     ← src/lib/providers.ts
  launcher.rs         Launcher API + event fan-out        ← src/hooks/useAgent.ts
  bin/
    warp_agents.rs    `warp-agents` CLI binary
```

## CLI usage

Build:

```bash
cargo build -p warp_agent_launcher --release
```

The binary lives at `target/release/warp-agents`.

Launch one agent and stream its output:

```bash
warp-agents one --provider claude --name backend --cwd . \
  --system-prompt "you are a backend dev" \
  --allowed-tools "Edit,Read,Bash"
```

Launch many from a JSON spec:

```bash
warp-agents launch --spec ./agents.json
```

```json
[
  {
    "name": "frontend",
    "cwd": "/path/to/repo",
    "provider_config": {
      "provider": "claude",
      "system_prompt": "React + Tailwind specialist",
      "allowed_tools": ["Edit", "Read", "Glob", "Grep"]
    }
  },
  {
    "name": "backend",
    "cwd": "/path/to/repo",
    "provider_config": {
      "provider": "gemini",
      "model": "gemini-2.5-pro"
    }
  },
  {
    "name": "reviewer",
    "cwd": "/path/to/repo",
    "provider_config": { "provider": "codex", "full_auto": false }
  }
]
```

REPL commands while agents run:
- `list` — show alive agents
- `send <name-or-id-prefix> <text>` — write a line to that agent's stdin
- `quit` — shut all of them down

## Library usage

```rust
use warp_agent_launcher::{Launcher, AgentSpec, ProviderConfig, ClaudeConfig};

let launcher = Launcher::new();
let events = launcher.subscribe();

let id = launcher.spawn_agent(AgentSpec::new(
    "backend",
    ProviderConfig::Claude(ClaudeConfig {
        system_prompt: Some("you are a backend dev".into()),
        ..Default::default()
    }),
    ".",
))?;

launcher.send_line(&id, "list the files in src/")?;

for event in events {
    // route to your UI / log / xterm emulator
}
```

## Design notes

- **One PTY per agent.** Mirrors GhostShell's `1 agente = 1 PTY = 1 proceso CLI`.
- **`portable-pty`** for cross-platform PTY (ConPTY on Windows, openpty on Unix). Warp's own terminal uses a custom local TTY layer in `app/src/terminal/local_tty/` — they do not collide.
- **No async runtime.** Each PTY reader runs on a dedicated `std::thread` and pushes bytes on a `crossbeam-channel`. Embedders that want async can adapt the `Receiver<AgentEvent>`.
- **Dangerous env vars filtered** (`LD_PRELOAD`, `NODE_OPTIONS`, …) — same allowlist as GhostShell.
- **Registry is metadata-only.** PTY ownership lives entirely in the pool; the registry only stores `{id, name, provider, cwd, status, template_id}`.

For the architectural mapping in depth, see [`specs/agent-launcher.md`](../../specs/agent-launcher.md) at the workspace root.
