//! One agent's definition in the registry: who it is and how to run it.

use serde::Deserialize;

use crate::{AgentConfig, AgentId};

/// An agent Monarch can launch, resume and show: its id, name and icon,
/// and its built-in launch configuration (`[agents.<id>]` in the user's
/// config takes its place). Read from `agents/<id>.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentDef {
    /// Its id.
    pub id: AgentId,
    /// How it calls itself (`Claude Code`).
    pub name: String,
    /// Its single-cell icon in the sidebar and tab bar.
    pub icon: char,
    /// How to launch and resume it, and its inbox quick answers.
    pub launch: AgentConfig,
}

impl AgentDef {
    /// Parses one definition.
    ///
    /// # Errors
    /// The text isn't a valid definition.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_definition_reads_its_launch_table() {
        let def = AgentDef::parse(
            "id = \"x\"\nname = \"X\"\nicon = \"✦\"\n[launch]\ncommand = \"x\"\nargs = [\"--fast\"]\n",
        )
        .expect("valid");
        assert_eq!(
            (def.id.as_str(), def.name.as_str(), def.icon),
            ("x", "X", '✦')
        );
        assert_eq!(def.launch.launch_argv(None), ["x", "--fast"]);
        assert!(def.launch.resume_args.is_empty(), "not resumable");
    }

    #[test]
    fn unknown_fields_and_wide_icons_are_refused() {
        let typo = "id = \"x\"\nname = \"X\"\nicon = \"✦\"\nicno = \"✦\"\n[launch]\n";
        assert!(AgentDef::parse(typo).is_err());
        let two = "id = \"x\"\nname = \"X\"\nicon = \"ab\"\n[launch]\n";
        assert!(AgentDef::parse(two).is_err(), "one character");
    }
}
