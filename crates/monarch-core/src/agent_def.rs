//! One agent's definition in the registry: who it is and how to run it.

use serde::Deserialize;

use crate::{AgentConfig, AgentId, Rgb};

/// An agent Monarch can launch, resume and show: its id, name and icon,
/// its launch configuration, and whether pickers offer it. Bundled ones
/// are read from `agents/<id>.toml`; `[agents.<id>]` in the user's config
/// changes them or adds more.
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
    /// Its icon's colour when the user's config gives one; else its theme
    /// token (bundled agents) or the text's own.
    #[serde(skip)]
    pub color: Option<Rgb>,
    /// Offered by `prefix A`, `prefix N` and ask (`enabled = false` in the
    /// user's config turns that off).
    #[serde(skip, default = "enabled")]
    pub enabled: bool,
}

const fn enabled() -> bool {
    true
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
        assert!(def.enabled && def.color.is_none(), "offered, theme colours");
    }

    #[test]
    fn unknown_fields_and_wide_icons_are_refused() {
        let typo = "id = \"x\"\nname = \"X\"\nicon = \"✦\"\nicno = \"✦\"\n[launch]\n";
        assert!(AgentDef::parse(typo).is_err());
        let two = "id = \"x\"\nname = \"X\"\nicon = \"ab\"\n[launch]\n";
        assert!(AgentDef::parse(two).is_err(), "one character");
    }
}
