//! `[agents.<id>]`: how to launch, resume and quick-answer each agent.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{AgentId, AgentRegistry};

/// The placeholder in `args` and `resume_args` that becomes the session id.
pub const SESSION_ID: &str = "{session_id}";
/// The placeholder in `prompt_args` that becomes the first prompt.
pub const PROMPT: &str = "{prompt}";

/// Launch configuration for one agent kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentConfig {
    /// Executable to run.
    pub command: String,
    /// Arguments for a fresh session. When `{session_id}` appears here
    /// Monarch chooses a UUID at launch and expands it, so the session can
    /// be resumed later; otherwise the agent picks its own id.
    pub args: Vec<String>,
    /// Arguments to resume a session. `{session_id}` expands to the id
    /// known for the pane; an argument mentioning it is left out when no
    /// id is known. Empty means the agent cannot be resumed and starts
    /// afresh after a server restart.
    pub resume_args: Vec<String>,
    /// Inbox quick answers: key → bytes sent to the pane (e.g. `"y" = "1"`).
    pub quick_answers: BTreeMap<String, String>,
    /// Arguments that hand a fresh session its first prompt, after the
    /// launch arguments; `{prompt}` expands to it. The default passes it
    /// as the last argument; empty means the agent can't be given one.
    pub prompt_args: Vec<String>,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            command: String::new(),
            args: Vec::new(),
            resume_args: Vec::new(),
            quick_answers: BTreeMap::new(),
            prompt_args: vec![PROMPT.to_owned()],
        }
    }
}

impl AgentConfig {
    /// The agents Monarch knows how to launch out of the box, by id.
    #[must_use]
    pub fn builtin() -> BTreeMap<String, Self> {
        AgentRegistry::builtin()
            .defs()
            .iter()
            .map(|def| (def.id.to_string(), def.launch.clone()))
            .collect()
    }

    /// The built-in configuration of `agent`; the default (no command)
    /// for one the registry doesn't know.
    #[must_use]
    pub fn for_agent(agent: &AgentId) -> Self {
        AgentRegistry::builtin()
            .get(agent)
            .map(|def| def.launch.clone())
            .unwrap_or_default()
    }

    /// What the inbox sends to this agent's pane for `key`, if the key is
    /// a quick answer (`y` on Claude Code presses `1`); `None` means type
    /// the key as it is.
    #[must_use]
    pub fn quick_answer(&self, key: char) -> Option<&str> {
        let mut buf = [0; 4];
        self.quick_answers
            .get(key.encode_utf8(&mut buf) as &str)
            .map(String::as_str)
    }

    /// Whether Monarch must choose a session id at launch: the launch
    /// arguments mention one.
    #[must_use]
    pub fn chooses_session_id(&self) -> bool {
        self.args.iter().any(|a| a.contains(SESSION_ID))
    }

    /// The command that starts a fresh session: `command` then `args`
    /// with `{session_id}` expanded (left out when `session_id` is `None`).
    #[must_use]
    pub fn launch_argv(&self, session_id: Option<&str>) -> Vec<String> {
        self.argv(&self.args, session_id)
    }

    /// Whether a fresh session can be handed its first prompt.
    #[must_use]
    pub fn takes_prompt(&self) -> bool {
        self.prompt_args.iter().any(|a| a.contains(PROMPT))
    }

    /// The arguments that hand a fresh session `prompt` (none when the
    /// agent can't take one).
    #[must_use]
    pub fn prompt_argv(&self, prompt: &str) -> Vec<String> {
        if !self.takes_prompt() {
            return Vec::new();
        }
        self.prompt_args
            .iter()
            .map(|a| a.replace(PROMPT, prompt))
            .collect()
    }

    /// The command that resumes a session, or `None` when this agent has
    /// no resume arguments.
    #[must_use]
    pub fn resume_argv(&self, session_id: Option<&str>) -> Option<Vec<String>> {
        (!self.resume_args.is_empty()).then(|| self.argv(&self.resume_args, session_id))
    }

    /// The executable's file name, as a process list shows it.
    #[must_use]
    pub fn program_name(&self) -> &str {
        self.command.rsplit('/').next().unwrap_or(&self.command)
    }

    /// Problems with this configuration of `id` (each falls back to the
    /// built-in agent).
    #[must_use]
    pub fn warnings(&self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        if id.parse::<AgentId>().is_err() {
            out.push(format!(
                "`agents.{id}` is not an agent Monarch can launch ({}); ignored",
                AgentRegistry::builtin().choices()
            ));
        } else if self.command.trim().is_empty() {
            out.push(format!(
                "`agents.{id}.command` is empty; the built-in `{id}` is used"
            ));
        }
        out
    }

    fn argv(&self, template: &[String], session_id: Option<&str>) -> Vec<String> {
        let mut argv = vec![self.command.clone()];
        for arg in template {
            match session_id {
                _ if !arg.contains(SESSION_ID) => argv.push(arg.clone()),
                Some(id) => argv.push(arg.replace(SESSION_ID, id)),
                None => {}
            }
        }
        argv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    impl AgentConfig {
        fn claude() -> Self {
            Self::for_agent(&AgentId::new("claude"))
        }

        fn codex() -> Self {
            Self::for_agent(&AgentId::new("codex"))
        }
    }

    #[test]
    fn prompts_go_last_unless_the_agent_says_otherwise() {
        let claude = AgentConfig::claude();
        assert_eq!(claude.prompt_argv("why?"), ["why?"]);
        let flagged = AgentConfig {
            prompt_args: strings(&["--prompt", PROMPT]),
            ..AgentConfig::default()
        };
        assert_eq!(flagged.prompt_argv("why?"), ["--prompt", "why?"]);
        let none = AgentConfig {
            prompt_args: Vec::new(),
            ..AgentConfig::default()
        };
        assert!(!none.takes_prompt());
        assert!(none.prompt_argv("why?").is_empty(), "never a stray flag");
    }

    #[test]
    fn claude_chooses_an_id_and_expands_it() {
        let claude = AgentConfig::claude();
        assert!(claude.chooses_session_id());
        assert_eq!(
            claude.launch_argv(Some("abc")),
            ["claude", "--session-id", "abc"]
        );
        assert_eq!(
            claude.resume_argv(Some("abc")).expect("resumable"),
            ["claude", "--resume", "abc"]
        );
    }

    #[test]
    fn codex_resumes_with_an_id_or_through_its_picker() {
        let codex = AgentConfig::codex();
        assert!(!codex.chooses_session_id());
        assert_eq!(codex.launch_argv(None), ["codex"]);
        assert_eq!(
            codex.resume_argv(Some("x")).expect("resumable"),
            ["codex", "resume", "x"]
        );
        assert_eq!(
            codex.resume_argv(None).expect("resumable"),
            ["codex", "resume"],
            "an argument needing an id is left out"
        );
    }

    #[test]
    fn empty_resume_args_mean_no_resume() {
        let agent = AgentConfig {
            resume_args: Vec::new(),
            ..AgentConfig::claude()
        };
        assert_eq!(agent.resume_argv(Some("abc")), None);
    }

    #[test]
    fn a_wrapper_keeps_its_flags_and_names_its_program() {
        let agent = AgentConfig {
            command: "/opt/bin/my-claude".into(),
            args: strings(&["--model", "opus", "--session-id", SESSION_ID]),
            ..AgentConfig::claude()
        };
        assert_eq!(
            agent.launch_argv(Some("id")),
            [
                "/opt/bin/my-claude",
                "--model",
                "opus",
                "--session-id",
                "id"
            ]
        );
        assert_eq!(agent.program_name(), "my-claude");
        assert_eq!(AgentConfig::codex().program_name(), "codex");
    }

    #[test]
    fn quick_answers_map_keys_and_leave_the_rest() {
        let claude = AgentConfig::claude();
        assert_eq!(claude.quick_answer('y'), Some("1"));
        assert_eq!(claude.quick_answer('n'), Some("\x1b"));
        assert_eq!(claude.quick_answer('2'), None, "typed as it is");
        assert_eq!(AgentConfig::codex().quick_answer('y'), Some("y"));
        assert_eq!(AgentConfig::default().quick_answer('y'), None);
    }

    #[test]
    fn warnings_name_unknown_agents_and_empty_commands() {
        assert!(AgentConfig::claude().warnings("claude").is_empty());
        let blank = AgentConfig {
            command: "  ".into(),
            ..AgentConfig::claude()
        };
        assert_eq!(blank.warnings("claude").len(), 1);
        assert!(blank.warnings("claude")[0].contains("built-in"));
        let unknown = AgentConfig::claude().warnings("aider");
        assert!(unknown[0].contains("not an agent"), "{unknown:?}");
    }

    #[test]
    fn builtin_covers_every_agent_and_strangers_get_nothing() {
        let builtin = AgentConfig::builtin();
        for id in AgentRegistry::builtin().ids() {
            assert_eq!(builtin[id.as_str()], AgentConfig::for_agent(id));
        }
        let stranger = AgentConfig::for_agent(&AgentId::new("aider"));
        assert_eq!(stranger, AgentConfig::default(), "no command to run");
    }
}
