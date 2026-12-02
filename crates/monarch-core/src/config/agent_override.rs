//! One `[agents.<id>]` table: changes to a bundled agent, or a new agent.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{AgentConfig, AgentDef, AgentId, Rgb};

/// The icon of a user's agent that names none.
const DEFAULT_ICON: char = '▸';

/// What the user's config says about one agent. Each field given replaces
/// the bundled agent's (quick answers merge key by key); a table for an
/// id Monarch doesn't bundle defines a new agent, which needs a
/// `command`. Pure data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentOverride {
    /// `false` leaves it out of `prefix A`, `prefix N` and ask; it is still
    /// recognised when run by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// How it calls itself (`Aider`); the id when new and unnamed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its single-cell icon; `▸` when new and unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<char>,
    /// Its icon's colour, `#rrggbb`; else its theme token, if bundled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The executable to run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Arguments for a fresh session (`{session_id}` as in [`AgentConfig`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// Arguments to resume a session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_args: Option<Vec<String>>,
    /// Arguments that hand a new session its first prompt (`{prompt}`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_args: Option<Vec<String>>,
    /// Inbox quick answers, added to (or replacing) the bundled ones.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub quick_answers: BTreeMap<String, String>,
}

impl AgentOverride {
    /// Agent `id` with this table laid over `bundled` (its definition, if
    /// Monarch bundles it), and what was wrong but could be ignored.
    ///
    /// # Errors
    /// The table can't make an agent (a bad id, or a new agent with no
    /// command); the message says why.
    pub fn apply(
        &self,
        id: &str,
        bundled: Option<&AgentDef>,
    ) -> Result<(AgentDef, Vec<String>), String> {
        check_id(id)?;
        let mut warnings = Vec::new();
        let command = self.command.as_deref().map(str::trim).unwrap_or_default();
        let mut def = match bundled {
            Some(def) => def.clone(),
            None if command.is_empty() => {
                return Err(format!(
                    "`agents.{id}` is not a bundled agent and has no `command`; ignored"
                ));
            }
            None => new_agent(id),
        };
        if !command.is_empty() {
            def.launch.command = command.to_owned();
        } else if self.command.is_some() {
            warnings.push(format!(
                "`agents.{id}.command` is empty; the bundled `{id}` is used"
            ));
        }
        self.lay_over(&mut def);
        if let Some(text) = &self.color {
            match text.parse::<Rgb>() {
                Ok(rgb) => def.color = Some(rgb),
                Err(why) => warnings.push(format!("`agents.{id}.color`: {why}")),
            }
        }
        Ok((def, warnings))
    }

    /// The fields that replace the definition's as they are.
    fn lay_over(&self, def: &mut AgentDef) {
        let launch = &mut def.launch;
        replace(&mut launch.args, self.args.as_ref());
        replace(&mut launch.resume_args, self.resume_args.as_ref());
        replace(&mut launch.prompt_args, self.prompt_args.as_ref());
        launch.quick_answers.extend(self.quick_answers.clone());
        replace(&mut def.name, self.name.as_ref());
        def.icon = self.icon.unwrap_or(def.icon);
        def.enabled = self.enabled.unwrap_or(def.enabled);
    }
}

fn replace<T: Clone>(field: &mut T, given: Option<&T>) {
    if let Some(value) = given {
        field.clone_from(value);
    }
}

/// A new agent named `id`, still without a command.
fn new_agent(id: &str) -> AgentDef {
    AgentDef {
        id: AgentId::new(id),
        name: id.to_owned(),
        icon: DEFAULT_ICON,
        launch: AgentConfig::default(),
        color: None,
        enabled: true,
    }
}

/// Ids appear in branch names (`ask/x-<id>`) and on the command line, so
/// they are lowercase letters, digits, `-` and `_`.
fn check_id(id: &str) -> Result<(), String> {
    let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if id.is_empty() || !id.chars().all(fine) {
        return Err(format!(
            "`agents.{id}`: an agent id is lowercase letters, digits, `-` and `_`; ignored"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentRegistry;

    fn parse(text: &str) -> AgentOverride {
        toml::from_str(text).expect("valid table")
    }

    fn bundled(id: &str) -> AgentDef {
        AgentRegistry::builtin().find(id).expect("bundled").clone()
    }

    #[test]
    fn a_partial_table_changes_only_what_it_names() {
        let claude = bundled("claude");
        let table = parse("args = [\"--model\", \"opus\"]\nquick_answers = { a = \"2\" }\n");
        let (def, warnings) = table.apply("claude", Some(&claude)).expect("applies");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(def.launch.command, "claude", "kept");
        assert_eq!(def.launch.resume_args, claude.launch.resume_args, "kept");
        assert_eq!(def.launch.args, ["--model", "opus"]);
        assert_eq!(
            def.launch.quick_answer('y'),
            Some("1"),
            "merged, not replaced"
        );
        assert_eq!(def.launch.quick_answer('a'), Some("2"));
        assert_eq!((def.icon, def.enabled), ('✻', true));
    }

    #[test]
    fn a_new_agent_needs_a_command_and_gets_defaults() {
        let table = parse("command = \"aider\"\ncolor = \"#ff8800\"\n");
        let (def, _) = table.apply("aider", None).expect("new agent");
        assert_eq!((def.name.as_str(), def.icon), ("aider", DEFAULT_ICON));
        assert_eq!(def.launch.launch_argv(None), ["aider"]);
        assert_eq!(def.launch.prompt_argv("hi"), ["hi"], "the last argument");
        assert_eq!(def.color, Some(Rgb::hex(0xff8800)));
        let err = parse("name = \"Aider\"\n").apply("aider", None);
        assert!(err.expect_err("no command").contains("no `command`"));
    }

    #[test]
    fn mistakes_are_reported_and_the_rest_applies() {
        let codex = bundled("codex");
        let table = parse("command = \" \"\ncolor = \"orange\"\nenabled = false\n");
        let (def, warnings) = table.apply("codex", Some(&codex)).expect("applies");
        assert_eq!(def.launch.command, "codex", "empty command ignored");
        assert!(!def.enabled);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[1].contains("#rrggbb"), "{warnings:?}");
        let bad = parse("command = \"x\"\n").apply("My Agent", None);
        assert!(bad.expect_err("bad id").contains("lowercase"));
    }
}
