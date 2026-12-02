//! `monarch hook …`: entry points agents' hook systems call.

use clap::Subcommand;

/// Which agent's hook is calling. Each reads that agent's hook JSON on
/// stdin and reports to the pane's session; outside Monarch (no
/// `MONARCH_PANE`) it does nothing, so a global hook install is safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Subcommand)]
pub enum HookCommand {
    /// A Claude Code hook (any event).
    Claude,
    /// A Codex hook (any event).
    Codex,
    /// A Gemini CLI hook (any event).
    Gemini,
    /// A GitHub Copilot CLI hook (any event, PascalCase names).
    Copilot,
    /// An OpenCode event, passed on by Monarch's OpenCode plugin.
    #[command(name = "opencode")]
    OpenCode,
}

/// The Claude Code events whose hooks report state: every event
/// `monarch hook claude` reads (a test holds the two lists together).
/// `SubagentStart` and `SubagentStop` are the only events that say when a
/// sub-agent starts and finishes; without them its row never leaves
/// Working.
const CLAUDE_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "PreCompact",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "StopFailure",
    "SessionEnd",
];

/// The Codex events whose hooks report state. Codex fires
/// `SubagentStart` and `SubagentStop` for children `spawn_agent` starts,
/// as Claude does for its sub-agents.
const CODEX_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PreCompact",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "Interrupt",
];

/// The Gemini CLI events whose hooks report state. Gemini fires no event
/// when a turn is cancelled or fails; its screen covers those.
const GEMINI_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "BeforeAgent",
    "BeforeTool",
    "AfterTool",
    "Notification",
    "AfterAgent",
    "PreCompress",
];

/// The Copilot CLI events whose hooks report state, by their PascalCase
/// names: those make Copilot send Claude Code's payload shape.
const COPILOT_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "PreCompact",
    "Stop",
];

/// The OpenCode events Monarch's plugin passes on. Some only carry what
/// later ones need (a tool's name, the turn's reply) and stay in the
/// plugin.
const OPENCODE_EVENTS: &[&str] = &[
    "session.created",
    "session.inbox.enqueued",
    "session.execution.started",
    "session.tool.input.started",
    "session.tool.called",
    "session.tool.success",
    "session.tool.failed",
    "permission.asked",
    "permission.replied",
    "session.text.ended",
    "session.execution.succeeded",
    "session.execution.failed",
    "session.execution.interrupted",
];

/// Seconds an agent waits for a hook; the hook finishes in milliseconds.
const TIMEOUT: u32 = 5;
/// Codex caps these events' hooks at 3 s and warns about longer ones.
const CODEX_SHORT: (&[&str], u32) = (&["SessionEnd", "Interrupt"], 3);

impl HookCommand {
    /// Every agent with hooks.
    pub const ALL: [Self; 5] = [
        Self::Claude,
        Self::Codex,
        Self::Gemini,
        Self::Copilot,
        Self::OpenCode,
    ];

    /// The subcommand's name: `monarch hook <name>`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::Copilot => "copilot",
            Self::OpenCode => "opencode",
        }
    }

    /// The agent's name for people.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini CLI",
            Self::Copilot => "GitHub Copilot",
            Self::OpenCode => "OpenCode",
        }
    }

    /// The hook events `monarch setup` installs for this agent.
    #[must_use]
    pub fn events(self) -> &'static [&'static str] {
        match self {
            Self::Claude => CLAUDE_EVENTS,
            Self::Codex => CODEX_EVENTS,
            Self::Gemini => GEMINI_EVENTS,
            Self::Copilot => COPILOT_EVENTS,
            Self::OpenCode => OPENCODE_EVENTS,
        }
    }

    /// The timeout to give `event`'s hook, in the agent's unit: seconds,
    /// or milliseconds for Gemini CLI.
    #[must_use]
    pub fn timeout(self, event: &str) -> u32 {
        match self {
            Self::Codex if CODEX_SHORT.0.contains(&event) => CODEX_SHORT.1,
            Self::Gemini => TIMEOUT * 1000,
            _ => TIMEOUT,
        }
    }

    /// The agent whose hook this is.
    #[must_use]
    pub fn agent(self) -> monarch_core::AgentId {
        monarch_core::AgentId::new(self.name())
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use crate::{Cli, Command};

    use super::*;

    #[test]
    fn parses_hook_claude() {
        let cli = Cli::try_parse_from(["monarch", "hook", "claude"]).expect("parses");
        assert!(matches!(
            cli.command,
            Some(Command::Hook(HookCommand::Claude))
        ));
        let codex = Cli::try_parse_from(["monarch", "hook", "codex"]).expect("parses");
        assert!(
            matches!(codex.command, Some(Command::Hook(c)) if c.agent() == monarch_core::AgentId::new("codex"))
        );
        let gemini = Cli::try_parse_from(["monarch", "hook", "gemini"]).expect("parses");
        assert!(
            matches!(gemini.command, Some(Command::Hook(c)) if c.agent() == monarch_core::AgentId::new("gemini"))
        );
        assert!(Cli::try_parse_from(["monarch", "hook", "amp"]).is_err());
    }

    #[test]
    fn names_match_the_subcommands() {
        for agent in HookCommand::ALL {
            let cli = Cli::try_parse_from(["monarch", "hook", agent.name()]).expect("parses");
            assert!(matches!(cli.command, Some(Command::Hook(c)) if c == agent));
        }
    }

    #[test]
    fn codex_caps_some_timeouts() {
        assert_eq!(HookCommand::Codex.timeout("Stop"), 5);
        assert_eq!(HookCommand::Codex.timeout("SessionEnd"), 3);
        assert_eq!(HookCommand::Claude.timeout("SessionEnd"), 5);
        assert!(HookCommand::Claude.events().contains(&"StopFailure"));
        assert!(HookCommand::Claude.events().contains(&"SubagentStop"));
        assert!(!HookCommand::Codex.events().contains(&"StopFailure"));
        assert!(HookCommand::Codex.events().contains(&"SubagentStop"));
        assert_eq!(
            HookCommand::Gemini.timeout("AfterAgent"),
            5000,
            "milliseconds"
        );
        assert_eq!(HookCommand::Copilot.timeout("Stop"), 5);
    }
}
