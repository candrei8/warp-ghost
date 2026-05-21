# Agent Launcher (PowerShell GUI)

Wizard gráfico inspirado en GhostShell que lanza N instancias de un CLI agente
(`claude` / `gemini` / `codex`) en ventanas paralelas. **Sin Rust, sin admin,
sin compilar nada**, solo PowerShell + Windows.

## Uso

**Doble click** en `launch-agents.cmd`. Te abre el wizard:

1. Elige la **working directory** (botón BROWSE o pega la ruta).
2. Elige el **layout** (1, 2, 4, 6, 8, 10, 12, 14 o 16 sesiones).
3. Elige el **CLI agente** (Claude / Gemini / Codex).
4. Opcionalmente, añade flags extra (ej. `--dangerously-skip-permissions`).
5. Pulsa **LAUNCH AGENTS** → se abren las N ventanas.

## Qué terminal usa

El script detecta automáticamente, en este orden:

| Prioridad | Terminal | ¿Auto-arranca el CLI? |
|---|---|---|
| 1 | **Warp** (`%LocalAppData%\Programs\Warp\Warp.exe`) | No — abre la ventana en el cwd y tú escribes el comando. (Warp no acepta comando inicial por CLI estándar.) |
| 2 | **Windows Terminal** (`wt.exe`, viene en Win11) | Sí — abre cada tab con el CLI ya corriendo. |
| 3 | **cmd.exe** (fallback) | Sí. |

**Recomendación:** si quieres que el CLI arranque solo en cada ventana, ten
Windows Terminal instalado y desinstala Warp temporalmente, o renómbralo.
Alternativa: edita `Find-PreferredTerminal` en `launcher.ps1` para forzar
`wt` aunque Warp esté instalado.

## Cómo funciona por dentro

```
launcher.ps1
├── Find-PreferredTerminal     → detecta Warp / wt / cmd
├── Build-AgentCommand         → ensambla "claude --foo --bar"
├── Start-AgentWindow          → lanza una ventana con ese comando
└── UI Windows Forms           → wizard estilo GhostShell
```

Cada click en LAUNCH hace un bucle `for i in 1..N` que llama a
`Start-AgentWindow` con un delay configurable entre lanzamientos
(STAGGER DELAY, por defecto 400 ms) para no saturar el shell del usuario.

## Si te sale "running scripts is disabled"

PowerShell bloquea `.ps1` por defecto. El `.cmd` lo evita con
`-ExecutionPolicy Bypass`. Si lo ejecutas directo:

```powershell
powershell -ExecutionPolicy Bypass -File .\launcher.ps1
```

O habilita firmas para el usuario actual (una sola vez):

```powershell
Set-ExecutionPolicy -Scope CurrentUser -ExecutionPolicy RemoteSigned
```

## Relación con `crates/warp_agent_launcher`

Este script es la capa de **presentación** que faltaba sobre el motor que
portamos de GhostShell. El crate Rust (`warp_agent_launcher`) sigue ahí para
quien quiera usarlo embebido en otro programa Rust o como binario CLI
(`warp-agents.exe`) tras compilar. Este `.ps1` cubre el mismo caso de uso
sin necesidad de compilar nada.

## Limitaciones conocidas

- **Warp no autoejecuta el comando**: si tu terminal preferida es Warp,
  tendrás que escribir `claude` (o el comando que sea) tú al abrir cada
  ventana. Esto es porque la CLI pública de Warp no expone un flag para
  "abre y ejecuta este comando". Si Warp añade ese flag en el futuro,
  edita la rama `'warp'` de `Start-AgentWindow` para usarlo.
- **Todas las N sesiones usan el mismo CLI y los mismos flags**. Si
  quieres mezclar (ej. 3 Claude + 1 Codex), lanza el wizard dos veces.
- Solo Windows.
