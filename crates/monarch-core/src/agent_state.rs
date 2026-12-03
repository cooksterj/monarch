//! The lifecycle state of an agent running in a pane.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::CoreError;

/// What an agent in a pane is doing, as fused from hooks, OSC
/// notifications, screen manifests and quiescence timers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AgentState {
    /// Actively processing a turn.
    Working,
    /// Waiting on the user (permission prompt, question, dialog).
    Blocked,
    /// Prompt visible, nothing happening.
    Idle,
    /// Ended its turn while work it started runs on in the background
    /// (a shell, a sub-agent): it resumes when that finishes, so it isn't
    /// asking for the user yet.
    Background,
    /// Finished a turn the user has not looked at yet.
    Done,
    /// Finished a turn the user has since looked at: still a check, but
    /// no longer asking for attention.
    Finished,
    /// The last turn failed.
    Error,
    /// The agent process exited.
    Exited,
    /// A plain shell or unrecognised program.
    #[default]
    Unknown,
}

impl AgentState {
    /// Every state, in sidebar sort order (most urgent first).
    pub const ALL: [Self; 9] = [
        Self::Blocked,
        Self::Error,
        Self::Done,
        Self::Working,
        Self::Background,
        Self::Finished,
        Self::Idle,
        Self::Exited,
        Self::Unknown,
    ];

    /// Whether this state belongs in the Attention Inbox.
    #[must_use]
    pub fn needs_attention(self) -> bool {
        matches!(self, Self::Blocked | Self::Done | Self::Error)
    }

    /// Whether the agent is at its prompt, so text typed into its pane
    /// becomes the next turn. Not while working, and never while blocked:
    /// typing there would answer the question it is asking.
    #[must_use]
    pub fn takes_prompt(self) -> bool {
        matches!(
            self,
            Self::Idle | Self::Background | Self::Done | Self::Finished | Self::Error
        )
    }

    /// Single-cell glyph shown in the sidebar and status bar.
    #[must_use]
    pub fn glyph(self) -> char {
        match self {
            Self::Working => '●',
            Self::Blocked => '◆',
            Self::Background => '◐',
            Self::Idle => '○',
            Self::Done | Self::Finished => '✓',
            Self::Error => '✗',
            Self::Exited => '■',
            Self::Unknown => '$',
        }
    }

    /// Human-readable label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Working => "Working",
            Self::Blocked => "Blocked",
            Self::Background => "Background",
            Self::Idle => "Idle",
            Self::Done => "Done",
            Self::Finished => "Finished",
            Self::Error => "Error",
            Self::Exited => "Exited",
            Self::Unknown => "Shell",
        }
    }
}

impl FromStr for AgentState {
    type Err = CoreError;

    /// Reads a state by its label (`blocked`, `Done`); `unknown` and
    /// `shell` both name a plain shell.
    fn from_str(text: &str) -> Result<Self, CoreError> {
        if text.eq_ignore_ascii_case("unknown") {
            return Ok(Self::Unknown);
        }
        Self::ALL
            .into_iter()
            .find(|s| s.label().eq_ignore_ascii_case(text))
            .ok_or_else(|| CoreError::UnknownState(text.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_parse_by_label() {
        assert_eq!(
            "blocked".parse::<AgentState>().ok(),
            Some(AgentState::Blocked)
        );
        assert_eq!("Done".parse::<AgentState>().ok(), Some(AgentState::Done));
        assert_eq!(
            "unknown".parse::<AgentState>().ok(),
            Some(AgentState::Unknown)
        );
        let err = "busy".parse::<AgentState>().expect_err("not a state");
        assert!(err.to_string().starts_with("unknown state \"busy\""));
    }

    #[test]
    fn only_an_agent_at_its_prompt_takes_one() {
        let taking: Vec<_> = AgentState::ALL
            .into_iter()
            .filter(|s| s.takes_prompt())
            .collect();
        assert_eq!(
            taking,
            [
                AgentState::Error,
                AgentState::Done,
                AgentState::Background,
                AgentState::Finished,
                AgentState::Idle
            ]
        );
    }

    #[test]
    fn only_blocked_done_and_error_need_attention() {
        let needy: Vec<_> = AgentState::ALL
            .into_iter()
            .filter(|s| s.needs_attention())
            .collect();
        assert_eq!(
            needy,
            [AgentState::Blocked, AgentState::Error, AgentState::Done]
        );
    }

    #[test]
    fn glyphs_are_unique_but_both_finishes_are_a_check() {
        let mut glyphs: Vec<char> = AgentState::ALL.iter().map(|s| s.glyph()).collect();
        glyphs.sort_unstable();
        glyphs.dedup();
        assert_eq!(glyphs.len(), AgentState::ALL.len() - 1);
        assert_eq!(AgentState::Finished.glyph(), AgentState::Done.glyph());
        assert_eq!(
            "finished".parse::<AgentState>().ok(),
            Some(AgentState::Finished)
        );
    }

    #[test]
    fn serde_uses_snake_case() {
        let json = serde_json::to_string(&AgentState::Blocked).ok();
        assert_eq!(json.as_deref(), Some("\"blocked\""));
    }
}
