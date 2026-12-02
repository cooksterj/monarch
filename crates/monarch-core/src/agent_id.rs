//! Which coding agent a pane runs, by its registry id (`claude`, `gemini`).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{AgentRegistry, CoreError};

/// The icon of an agent the registry doesn't know (one from a newer
/// build, say): plain Unicode, never confused with text.
const UNKNOWN_ICON: char = '▸';

/// An agent's id in the [`AgentRegistry`]: the name used on the command
/// line, in config (`[agents.<id>]`) and in files. Serialises as that name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AgentId(String);

impl AgentId {
    /// The id `id`, known to the registry or not.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Its single-cell icon in the sidebar and tab bar.
    #[must_use]
    pub fn icon(&self) -> char {
        AgentRegistry::current()
            .get(self)
            .map_or(UNKNOWN_ICON, |def| def.icon)
    }

    /// How the agent calls itself, for notices (`Claude Code`); the id
    /// for one the agents in effect don't include.
    #[must_use]
    pub fn display_name(&self) -> String {
        AgentRegistry::current()
            .get(self)
            .map_or_else(|| self.0.clone(), |def| def.name.clone())
    }
}

impl fmt::Display for AgentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for AgentId {
    type Err = CoreError;

    /// An agent in effect (bundled or from the config), by id in any
    /// case (`Claude`).
    fn from_str(text: &str) -> Result<Self, CoreError> {
        AgentRegistry::current()
            .find(text)
            .map(|def| def.id.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_agents_parse_in_any_case_and_print_their_id() {
        let claude: AgentId = "Claude".parse().expect("known");
        assert_eq!(claude, AgentId::new("claude"));
        assert_eq!(claude.to_string(), "claude");
        assert_eq!(claude.display_name(), "Claude Code");
    }

    #[test]
    fn unknown_agents_are_rejected_with_the_choices() {
        let err = "nope".parse::<AgentId>().expect_err("unknown");
        assert!(err.to_string().contains("claude, codex, gemini"), "{err}");
    }

    #[test]
    fn each_agent_has_its_own_icon_and_strangers_a_fallback() {
        let (claude, codex) = (AgentId::new("claude"), AgentId::new("codex"));
        assert_eq!((claude.icon(), codex.icon()), ('✻', '⌬'));
        let stranger = AgentId::new("from-a-newer-build");
        assert_eq!(stranger.icon(), UNKNOWN_ICON);
        assert_eq!(stranger.display_name(), "from-a-newer-build");
    }

    #[test]
    fn serialises_as_its_name() {
        let codex = AgentId::new("codex");
        assert_eq!(serde_json::to_string(&codex).expect("json"), "\"codex\"");
        let back: AgentId = serde_json::from_str("\"codex\"").expect("json");
        assert_eq!(back, codex);
    }
}
