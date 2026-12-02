//! What the user's config says about starting panes: agent commands,
//! scrollback, extra environment and whether restore relaunches agents.

use std::collections::BTreeMap;
use std::path::PathBuf;

use monarch_core::{AgentConfig, AgentId, AgentRegistry, Config};

use crate::PaneSpec;

/// The parts of the config a server consults when it starts a pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchConfig {
    /// How each agent is launched and resumed: the bundled agents with
    /// the `[agents.<id>]` tables laid over them, and the user's own.
    pub agents: BTreeMap<AgentId, AgentConfig>,
    /// Scrollback lines for shell panes.
    pub scrollback: usize,
    /// Scrollback lines for panes Monarch started as an agent.
    pub agent_scrollback: usize,
    /// Extra environment for every pane (Monarch's own variables win).
    pub env: BTreeMap<String, String>,
    /// Relaunch agents when restoring a session; off, their panes come
    /// back as shells in the same directory.
    pub resume_agents: bool,
    /// The agents whose program is installed, which clients offer: every
    /// agent until the server checks its `PATH` at start.
    pub installed: Vec<AgentId>,
}

impl Default for LaunchConfig {
    fn default() -> Self {
        Self::from(&Config::default())
    }
}

impl From<&Config> for LaunchConfig {
    fn from(config: &Config) -> Self {
        let registry = config.registry();
        Self {
            installed: registry.ids().cloned().collect(),
            agents: registry
                .defs()
                .iter()
                .map(|def| (def.id.clone(), def.launch.clone()))
                .collect(),
            scrollback: config.terminal.scrollback,
            agent_scrollback: config.terminal.agent_scrollback,
            env: config.terminal.env.clone(),
            resume_agents: config.session.resume_agents,
        }
    }
}

impl LaunchConfig {
    /// How `agent` is launched.
    #[must_use]
    pub fn agent(&self, agent: &AgentId) -> AgentConfig {
        self.agents
            .get(agent)
            .cloned()
            .unwrap_or_else(|| AgentConfig::for_agent(agent))
    }

    /// Only the agents whose command can be run with `path` as `PATH`
    /// count as installed.
    #[must_use]
    pub fn checking_path(mut self, path: &[PathBuf]) -> Self {
        self.installed = (self.agents.iter())
            .filter(|(_, agent)| agent.installed_in(path))
            .map(|(id, _)| id.clone())
            .collect();
        self
    }

    /// The scrollback `spec`'s pane gets.
    #[must_use]
    pub fn scrollback_for(&self, spec: &PaneSpec) -> usize {
        if spec.agent.is_some() {
            self.agent_scrollback
        } else {
            self.scrollback
        }
    }

    /// Which agent a foreground program is, by its name: the configured
    /// commands (a wrapper named in `command`) and the bundled names.
    #[must_use]
    pub fn programs(&self) -> BTreeMap<String, AgentId> {
        let mut out = AgentRegistry::builtin().programs();
        for (id, agent) in &self.agents {
            out.entry(agent.program_name().to_owned())
                .or_insert_with(|| id.clone());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matches_the_default_config() {
        let launch = LaunchConfig::default();
        assert_eq!(launch.scrollback, 10_000);
        assert_eq!(launch.agent_scrollback, 5_000);
        assert!(launch.env.is_empty() && launch.resume_agents);
        assert_eq!(launch.agent(&AgentId::new("claude")).command, "claude");
    }

    #[test]
    fn agents_get_the_smaller_scrollback() {
        let launch = LaunchConfig {
            scrollback: 9,
            agent_scrollback: 4,
            ..LaunchConfig::default()
        };
        let agent = PaneSpec::agent(AgentId::new("codex"), &launch.agent(&AgentId::new("codex")));
        assert_eq!(launch.scrollback_for(&agent), 4);
        assert_eq!(launch.scrollback_for(&PaneSpec::default()), 9);
    }

    #[test]
    fn a_configured_wrapper_is_known_by_name_beside_the_builtins() {
        let table = |command: &str| monarch_core::AgentOverride {
            command: Some(command.to_owned()),
            ..monarch_core::AgentOverride::default()
        };
        let mut config = Config::default();
        config
            .agents
            .insert("claude".into(), table("/opt/my-claude"));
        config.agents.insert("aider".into(), table("aider"));
        let programs = LaunchConfig::from(&config).programs();
        assert_eq!(programs.get("my-claude"), Some(&AgentId::new("claude")));
        assert_eq!(
            programs.get("aider"),
            Some(&AgentId::new("aider")),
            "the user's own"
        );
        assert_eq!(programs.get("claude"), Some(&AgentId::new("claude")));
        assert_eq!(programs.get("codex"), Some(&AgentId::new("codex")));
        assert_eq!(programs.get("zsh"), None);
    }

    #[test]
    fn installed_agents_are_every_agent_until_the_path_is_checked() {
        let launch = LaunchConfig::default();
        assert_eq!(launch.installed.len(), launch.agents.len());
        let checked = launch.checking_path(&[PathBuf::from("/nonexistent")]);
        assert!(checked.installed.is_empty(), "{:?}", checked.installed);
    }

    #[test]
    fn a_missing_kind_falls_back_to_the_builtin() {
        let launch = LaunchConfig {
            agents: BTreeMap::new(),
            ..LaunchConfig::default()
        };
        assert_eq!(
            launch.agent(&AgentId::new("codex")),
            AgentConfig::for_agent(&AgentId::new("codex"))
        );
    }
}
