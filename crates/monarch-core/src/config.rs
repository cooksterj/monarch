//! The root of Monarch's user configuration (`~/.config/monarch/config.toml`).
//!
//! Each `[section]` is its own type in `config/`. Every field has a default,
//! so an empty or missing file is a valid configuration.

mod agent_override;
mod agents;
mod keys;
mod loader;
mod mouse_mode;
mod projects;
mod session;
mod terminal;
mod theme;
mod ui;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{AgentId, AgentRegistry};

pub use agent_override::AgentOverride;
pub use agents::{AgentConfig, PROMPT, SESSION_ID};
pub use keys::KeysConfig;
pub use loader::{ConfigLoader, LoadedConfig};
pub use mouse_mode::MouseMode;
pub use projects::ProjectsConfig;
pub use session::SessionConfig;
pub use terminal::TerminalConfig;
pub use theme::ThemeConfig;
pub use ui::UiConfig;

/// The complete user configuration.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `[keys]`: prefix chord and binding preset.
    pub keys: KeysConfig,
    /// `[ui]`: sidebar, mouse and layout chrome.
    pub ui: UiConfig,
    /// `[theme]`: colour theme selection.
    pub theme: ThemeConfig,
    /// `[agents.<id>]`: changes to the bundled agents, and new ones.
    pub agents: BTreeMap<String, AgentOverride>,
    /// `[terminal]`: shell and scrollback for panes.
    pub terminal: TerminalConfig,
    /// `[projects]`: git worktree placement.
    pub projects: ProjectsConfig,
    /// `[session]`: session naming and restore behaviour.
    pub session: SessionConfig,
}

impl Config {
    /// The default configuration rendered as commented-free TOML, used by
    /// `monarch config default` so docs and defaults never diverge.
    #[must_use]
    pub fn default_toml() -> String {
        toml::to_string_pretty(&Self::default()).unwrap_or_default()
    }

    /// The agents in effect: the bundled ones with the `[agents]` tables
    /// laid over them.
    #[must_use]
    pub fn registry(&self) -> AgentRegistry {
        AgentRegistry::with_overrides(&self.agents).0
    }

    /// How to launch `agent` under this config (the default, with no
    /// command, for an agent it doesn't know).
    #[must_use]
    pub fn agent(&self, agent: &AgentId) -> AgentConfig {
        self.registry()
            .get(agent)
            .map(|def| def.launch.clone())
            .unwrap_or_default()
    }

    /// What in the `[agents]` tables was ignored, and why.
    #[must_use]
    pub fn agent_warnings(&self) -> Vec<String> {
        AgentRegistry::with_overrides(&self.agents).1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_toml_round_trips() {
        let text = Config::default_toml();
        let parsed: Config = toml::from_str(&text).expect("default config parses");
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn empty_file_is_the_default() {
        let parsed: Config = toml::from_str("").expect("empty config parses");
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn by_default_the_bundled_agents_are_in_effect() {
        let config = Config::default();
        assert!(config.agents.is_empty(), "nothing changed");
        assert_eq!(&config.registry(), AgentRegistry::builtin());
    }

    #[test]
    fn agent_lookup_honours_partial_tables() {
        let config: Config = toml::from_str(
            "[agents.claude]\nargs = [\"--model\", \"opus\"]\n[agents.codex]\ncommand = \"\"\n\
             [agents.aider]\ncommand = \"aider\"\n",
        )
        .expect("config");
        let claude = config.agent(&AgentId::new("claude"));
        assert_eq!(claude.launch_argv(None), ["claude", "--model", "opus"]);
        assert_eq!(config.agent(&AgentId::new("codex")).command, "codex");
        assert_eq!(config.agent(&AgentId::new("aider")).command, "aider");
        assert_eq!(config.agent(&AgentId::new("zed")), AgentConfig::default());
        assert_eq!(config.agent_warnings().len(), 1, "the empty command");
        assert!(
            !Config::default_toml().contains("[agents."),
            "nothing to change"
        );
    }
}
