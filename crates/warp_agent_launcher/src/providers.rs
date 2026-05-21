//! Provider definitions and command construction.
//!
//! Mirrors `src/lib/providers.ts` from GhostShell: defines the three supported
//! agent CLIs and how to assemble their launch command from a config struct.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Gemini,
    Codex,
}

impl Provider {
    pub fn label(&self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Gemini => "Gemini",
            Provider::Codex => "Codex",
        }
    }

    pub fn default_binary(&self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Gemini => "gemini",
            Provider::Codex => "codex",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "claude" => Some(Provider::Claude),
            "gemini" => Some(Provider::Gemini),
            "codex" => Some(Provider::Codex),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClaudeConfig {
    pub binary_override: Option<String>,
    pub system_prompt: Option<String>,
    pub allowed_tools: Vec<String>,
    pub max_turns: Option<u32>,
    pub dangerously_skip_permissions: bool,
    pub custom_flags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GeminiConfig {
    pub binary_override: Option<String>,
    pub model: Option<String>,
    pub yolo: bool,
    pub sandbox: bool,
    pub debug: bool,
    pub custom_flags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CodexConfig {
    pub binary_override: Option<String>,
    pub full_auto: bool,
    pub sandbox: Option<String>,
    pub custom_flags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "lowercase")]
pub enum ProviderConfig {
    Claude(ClaudeConfig),
    Gemini(GeminiConfig),
    Codex(CodexConfig),
}

impl ProviderConfig {
    pub fn provider(&self) -> Provider {
        match self {
            ProviderConfig::Claude(_) => Provider::Claude,
            ProviderConfig::Gemini(_) => Provider::Gemini,
            ProviderConfig::Codex(_) => Provider::Codex,
        }
    }
}

/// Build the argv array that should be exec'd inside the PTY for this agent.
///
/// Returns `(program, args)`. The PTY pool feeds this to `CommandBuilder::new(program)`
/// and `cmd.args(args)`. We deliberately produce argv rather than a shell string
/// so we never depend on shell quoting being right.
pub fn build_launch_command(config: &ProviderConfig, resume: bool) -> (String, Vec<String>) {
    match config {
        ProviderConfig::Claude(c) => build_claude(c, resume),
        ProviderConfig::Gemini(c) => build_gemini(c, resume),
        ProviderConfig::Codex(c) => build_codex(c, resume),
    }
}

fn build_claude(c: &ClaudeConfig, resume: bool) -> (String, Vec<String>) {
    let program = c
        .binary_override
        .clone()
        .unwrap_or_else(|| Provider::Claude.default_binary().to_string());

    let mut args = Vec::new();

    if resume {
        args.push("--continue".to_string());
    }
    if c.dangerously_skip_permissions {
        args.push("--dangerously-skip-permissions".to_string());
    }
    if let Some(prompt) = &c.system_prompt {
        if !resume {
            args.push("--system-prompt".to_string());
            args.push(prompt.clone());
        }
    }
    if !c.allowed_tools.is_empty() {
        args.push("--allowed-tools".to_string());
        args.push(c.allowed_tools.join(","));
    }
    if let Some(max) = c.max_turns {
        args.push("--max-turns".to_string());
        args.push(max.to_string());
    }
    args.extend(c.custom_flags.iter().cloned());

    (program, args)
}

fn build_gemini(c: &GeminiConfig, resume: bool) -> (String, Vec<String>) {
    let program = c
        .binary_override
        .clone()
        .unwrap_or_else(|| Provider::Gemini.default_binary().to_string());

    let mut args = Vec::new();
    if resume {
        args.push("--resume".to_string());
        args.push("latest".to_string());
    }
    if let Some(model) = &c.model {
        args.push("-m".to_string());
        args.push(model.clone());
    }
    if c.yolo {
        args.push("--approval-mode=yolo".to_string());
    }
    if c.sandbox {
        args.push("--sandbox".to_string());
    }
    if c.debug {
        args.push("--debug".to_string());
    }
    args.extend(c.custom_flags.iter().cloned());

    (program, args)
}

fn build_codex(c: &CodexConfig, resume: bool) -> (String, Vec<String>) {
    let program = c
        .binary_override
        .clone()
        .unwrap_or_else(|| Provider::Codex.default_binary().to_string());

    if resume {
        return (program, vec!["resume".to_string(), "--last".to_string()]);
    }

    let mut args = Vec::new();
    if c.full_auto {
        args.push("--full-auto".to_string());
    }
    if let Some(sb) = &c.sandbox {
        args.push("--sandbox".to_string());
        args.push(sb.clone());
    }
    args.extend(c.custom_flags.iter().cloned());

    (program, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_fresh_run_includes_system_prompt() {
        let cfg = ProviderConfig::Claude(ClaudeConfig {
            system_prompt: Some("you are a backend dev".into()),
            allowed_tools: vec!["Edit".into(), "Read".into()],
            ..Default::default()
        });
        let (prog, args) = build_launch_command(&cfg, false);
        assert_eq!(prog, "claude");
        assert!(args.iter().any(|a| a == "--system-prompt"));
        assert!(args.iter().any(|a| a == "you are a backend dev"));
        assert!(args.iter().any(|a| a == "Edit,Read"));
    }

    #[test]
    fn claude_resume_omits_system_prompt() {
        let cfg = ProviderConfig::Claude(ClaudeConfig {
            system_prompt: Some("ignored on resume".into()),
            ..Default::default()
        });
        let (_, args) = build_launch_command(&cfg, true);
        assert!(args.iter().any(|a| a == "--continue"));
        assert!(!args.iter().any(|a| a == "--system-prompt"));
    }

    #[test]
    fn codex_resume_is_subcommand() {
        let cfg = ProviderConfig::Codex(CodexConfig::default());
        let (prog, args) = build_launch_command(&cfg, true);
        assert_eq!(prog, "codex");
        assert_eq!(args, vec!["resume", "--last"]);
    }

    #[test]
    fn provider_parse_is_case_insensitive() {
        assert_eq!(Provider::parse("Claude"), Some(Provider::Claude));
        assert_eq!(Provider::parse("GEMINI"), Some(Provider::Gemini));
        assert_eq!(Provider::parse("codex"), Some(Provider::Codex));
        assert_eq!(Provider::parse("bogus"), None);
    }
}
