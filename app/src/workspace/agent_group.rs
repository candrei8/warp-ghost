//! Build a `LaunchConfig` that spawns N CLI-agent terminals in a grid.
//!
//! The wizard ("Configure Launch") and the keybindings dispatch into this
//! module to turn a count + provider + cwd into a ready-to-execute
//! `LaunchConfig`. The launch_config machinery in `app/src/launch_configs/`
//! and `app/src/pane_group/mod.rs::pane_tree_from_template_recursive` already
//! knows how to materialise that template into real panes with an auto-running
//! initial command, so we don't touch the runtime at all.

use std::path::PathBuf;

use crate::launch_configs::launch_config::{
    CommandTemplate, LaunchConfig, PaneMode, PaneTemplateType, SplitDirection, TabTemplate,
    WindowTemplate,
};

/// Which CLI agent each pane should auto-run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentProvider {
    Claude,
    Gemini,
    Codex,
}

impl AgentProvider {
    pub fn label(self) -> &'static str {
        match self {
            AgentProvider::Claude => "Claude",
            AgentProvider::Gemini => "Gemini",
            AgentProvider::Codex => "Codex",
        }
    }

    /// Bare CLI command run on each spawned pane.
    ///
    /// On Windows we explicitly target the `.cmd` wrapper that `npm install -g`
    /// drops next to the `.ps1` and bare-name shims. PowerShell's default
    /// `ExecutionPolicy` (`Restricted`) blocks unsigned `.ps1` files, which is
    /// exactly what npm produces, so calling the bare `claude` from a
    /// PowerShell pane fails with `UnauthorizedAccess`. The `.cmd` wrapper is
    /// not subject to that policy and runs in cmd.exe under the hood, so it
    /// works regardless of the user's PowerShell configuration.
    pub fn default_command(self) -> &'static str {
        #[cfg(target_os = "windows")]
        {
            match self {
                AgentProvider::Claude => "claude.cmd",
                AgentProvider::Gemini => "gemini.cmd",
                AgentProvider::Codex => "codex.cmd",
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            match self {
                AgentProvider::Claude => "claude",
                AgentProvider::Gemini => "gemini",
                AgentProvider::Codex => "codex",
            }
        }
    }

    /// Resolve to the actual command string each pane should run, including
    /// permission-bypass flags where applicable. `bypass_permissions` maps
    /// to `--dangerously-skip-permissions` for Claude (no-op for the others
    /// since they don't have an exact equivalent flag).
    pub fn command_with_flags(self, bypass_permissions: bool) -> String {
        let bin = self.default_command();
        match self {
            AgentProvider::Claude if bypass_permissions => {
                format!("{} --dangerously-skip-permissions", bin)
            }
            _ => bin.to_string(),
        }
    }
}

/// How to arrange N panes inside the single tab.
///
/// The convention in `launch_config::SplitDirection`:
/// - `Vertical` = panes stacked top→bottom (separator is a horizontal line).
/// - `Horizontal` = panes side-by-side left→right (separator is a vertical line).
///
/// For each N we want a roughly-square grid: a column of M rows where each row
/// is a horizontal strip of K panes (so the outer split is Vertical, the
/// inner splits are Horizontal).
fn grid_dims(count: u32) -> (u32, u32) {
    match count {
        1 => (1, 1),
        2 => (1, 2),
        3 => (1, 3),
        4 => (2, 2),
        5 => (2, 3),  // 1 row of 2 + 1 row of 3 (we pad with extra in the last row)
        6 => (2, 3),
        7 => (2, 4),
        8 => (2, 4),
        9 => (3, 3),
        10 => (3, 4),
        11 => (3, 4),
        12 => (3, 4),
        13 => (4, 4),
        14 => (4, 4),
        15 => (4, 4),
        16 => (4, 4),
        _ => {
            // For arbitrary counts, prefer rows<=cols with rows*cols >= count.
            let mut rows = (count as f64).sqrt().floor() as u32;
            if rows == 0 {
                rows = 1;
            }
            let cols = count.div_ceil(rows);
            (rows, cols)
        }
    }
}

fn make_leaf(cwd: &PathBuf, command: &str, is_focused: bool) -> PaneTemplateType {
    PaneTemplateType::PaneTemplate {
        cwd: cwd.clone(),
        commands: vec![CommandTemplate {
            exec: command.to_string(),
        }],
        is_focused: if is_focused { Some(true) } else { None },
        pane_mode: PaneMode::Terminal,
        shell: None,
    }
}

/// Build a single-window, single-tab LaunchConfig with `count` panes laid out
/// in a roughly-square grid. Each pane runs the provider CLI (with
/// `--dangerously-skip-permissions` appended for Claude when
/// `bypass_permissions` is true).
pub fn build_agent_group_launch_config_with_options(
    count: u32,
    cwd: PathBuf,
    provider: AgentProvider,
    bypass_permissions: bool,
) -> LaunchConfig {
    let command = provider.command_with_flags(bypass_permissions);
    let layout = build_grid_tab_layout(count.max(1), &cwd, &command);

    let tab = TabTemplate {
        title: Some(format!("{} ×{}", provider.label(), count.max(1))),
        layout,
        color: None,
    };

    LaunchConfig {
        name: format!("Launch {} {} agents", count.max(1), provider.label()),
        active_window_index: Some(0),
        windows: vec![WindowTemplate {
            active_tab_index: Some(0),
            tabs: vec![tab],
        }],
    }
}

/// Build a single tab whose `layout` is a grid of `count` panes, each one
/// auto-running `command` from `cwd`.
fn build_grid_tab_layout(count: u32, cwd: &PathBuf, command: &str) -> PaneTemplateType {
    if count <= 1 {
        return make_leaf(cwd, command, true);
    }

    let (rows, cols) = grid_dims(count);

    // One row = horizontal split of up-to `cols` panes.
    let mut remaining = count;
    let mut row_branches: Vec<PaneTemplateType> = Vec::with_capacity(rows as usize);
    let mut first_pane_assigned = false;

    for _row in 0..rows {
        let this_row = remaining.min(cols);
        if this_row == 0 {
            break;
        }
        remaining -= this_row;

        if this_row == 1 {
            let is_first = !first_pane_assigned;
            first_pane_assigned = true;
            row_branches.push(make_leaf(cwd, command, is_first));
        } else {
            let panes = (0..this_row)
                .map(|_| {
                    let is_first = !first_pane_assigned;
                    first_pane_assigned = true;
                    make_leaf(cwd, command, is_first)
                })
                .collect::<Vec<_>>();
            row_branches.push(PaneTemplateType::PaneBranchTemplate {
                split_direction: SplitDirection::Horizontal,
                panes,
            });
        }
    }

    if row_branches.len() == 1 {
        row_branches.into_iter().next().expect("checked len == 1")
    } else {
        PaneTemplateType::PaneBranchTemplate {
            split_direction: SplitDirection::Vertical,
            panes: row_branches,
        }
    }
}

/// Backwards-compat thin wrapper. Equivalent to calling
/// `build_agent_group_launch_config_with_options(.., bypass_permissions=false)`.
pub fn build_agent_group_launch_config(
    count: u32,
    cwd: PathBuf,
    provider: AgentProvider,
) -> LaunchConfig {
    build_agent_group_launch_config_with_options(count, cwd, provider, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_agent_is_flat_leaf() {
        let cfg = build_agent_group_launch_config(1, PathBuf::from("."), AgentProvider::Claude);
        let layout = &cfg.windows[0].tabs[0].layout;
        match layout {
            PaneTemplateType::PaneTemplate { commands, .. } => {
                assert_eq!(commands.len(), 1);
                assert_eq!(commands[0].exec, "claude");
            }
            _ => panic!("expected a flat leaf for count=1"),
        }
    }

    #[test]
    fn four_agents_is_2x2_grid() {
        let cfg = build_agent_group_launch_config(4, PathBuf::from("."), AgentProvider::Gemini);
        let layout = &cfg.windows[0].tabs[0].layout;
        match layout {
            PaneTemplateType::PaneBranchTemplate {
                split_direction,
                panes,
            } => {
                assert_eq!(*split_direction, SplitDirection::Vertical);
                assert_eq!(panes.len(), 2, "expected two rows");
                for row in panes {
                    match row {
                        PaneTemplateType::PaneBranchTemplate {
                            split_direction,
                            panes,
                        } => {
                            assert_eq!(*split_direction, SplitDirection::Horizontal);
                            assert_eq!(panes.len(), 2);
                        }
                        _ => panic!("expected row to be a horizontal branch"),
                    }
                }
            }
            _ => panic!("expected a branch for count=4"),
        }
    }

    #[test]
    fn six_agents_uses_2x3_grid() {
        let cfg = build_agent_group_launch_config(6, PathBuf::from("."), AgentProvider::Codex);
        let (rows, cols) = grid_dims(6);
        assert_eq!((rows, cols), (2, 3));

        let layout = &cfg.windows[0].tabs[0].layout;
        let PaneTemplateType::PaneBranchTemplate { panes, .. } = layout else {
            panic!("expected outer branch")
        };
        assert_eq!(panes.len(), 2);
        for row in panes {
            let PaneTemplateType::PaneBranchTemplate { panes, .. } = row else {
                panic!("expected inner branch")
            };
            assert_eq!(panes.len(), 3);
        }
    }
}
