//! What to run in a new pane and the environment it gets.

use std::path::PathBuf;

use monarch_core::{AgentConfig, AgentId, PaneId};
use portable_pty::CommandBuilder;

use crate::{PaneAgent, PaneEnv};

/// Variables from enclosing multiplexers that would mislead programs.
const FOREIGN_VARS: [&str; 5] = ["TMUX", "TMUX_PANE", "STY", "ZELLIJ", "ZELLIJ_SESSION_NAME"];

/// A program to start in a pane. An empty `argv` means the user's shell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaneSpec {
    /// Program and arguments.
    pub argv: Vec<String>,
    /// Working directory; the server's when `None`.
    pub cwd: Option<PathBuf>,
    /// The agent this pane runs, when Monarch launched it as one.
    pub agent: Option<PaneAgent>,
}

impl PaneSpec {
    /// A spec opening `file` with `editor` in `cwd`. The editor text is
    /// run by `sh` with the file as its last argument, as git runs
    /// `$EDITOR`, so `code --wait` works; the file is never parsed as
    /// shell text.
    #[must_use]
    pub fn edit(editor: &str, file: &str, cwd: PathBuf) -> Self {
        Self {
            argv: vec![
                "/bin/sh".into(),
                "-c".into(),
                format!("{editor} \"$@\""),
                editor.into(),
                file.into(),
            ],
            cwd: Some(cwd),
            agent: None,
        }
    }

    /// An [`Self::edit`] spec opening at `line` (from 1): `file:line` for
    /// the editors that read it so (helix, VS Code, Sublime, Zed), else
    /// `+line` before the file, as vi, nano, emacs and micro take it.
    #[must_use]
    pub fn at_line(mut self, editor: &str, line: usize) -> Self {
        let program = editor.split_whitespace().next().unwrap_or_default();
        let name = program.rsplit('/').next().unwrap_or(program);
        let Some(file) = self.argv.pop() else {
            return self;
        };
        match name {
            "hx" | "helix" | "subl" | "zed" => self.argv.push(format!("{file}:{line}")),
            "code" | "codium" | "cursor" => {
                self.argv
                    .extend(["-g".to_owned(), format!("{file}:{line}")]);
            }
            _ => self.argv.extend([format!("+{line}"), file]),
        }
        self
    }

    /// A spec running `sh -c <command>` style shell text with the user's shell.
    #[must_use]
    pub fn shell_command(command: &str) -> Self {
        Self {
            argv: vec![user_shell(), "-c".into(), command.into()],
            ..Self::default()
        }
    }

    /// A new session of agent `kind` launched as `config` says (by default
    /// Claude Code gets a chosen session id so it can be resumed after a
    /// restart).
    #[must_use]
    pub fn agent(kind: AgentId, config: &AgentConfig) -> Self {
        let agent = PaneAgent::new_session(kind, config);
        Self {
            argv: agent.launch_argv(config),
            cwd: None,
            agent: Some(agent),
        }
    }

    /// The same pane with `prompt` as the agent's first message, handed
    /// over as `config` says (`--prompt <text>`, or the last argument).
    /// Only the first launch has it; a restored agent resumes instead.
    #[must_use]
    pub fn with_prompt(mut self, prompt: &str, config: &AgentConfig) -> Self {
        self.argv.extend(config.prompt_argv(prompt));
        self
    }

    /// The command to spawn, with an honest environment (G11): the user's
    /// extra variables, then xterm-class `TERM`, `TERM_PROGRAM=monarch` and
    /// Monarch's own variables (which win), and no variables from an
    /// enclosing tmux/screen/zellij.
    #[must_use]
    pub fn command(&self, pane: PaneId, env: &PaneEnv) -> CommandBuilder {
        let mut argv = self.argv.iter();
        let program = argv.next().cloned().unwrap_or_else(user_shell);
        let mut cmd = CommandBuilder::new(program);
        cmd.args(argv);
        if let Some(cwd) = self.cwd.clone().or_else(|| std::env::current_dir().ok()) {
            cmd.cwd(cwd);
        }
        for (key, value) in &env.extra {
            cmd.env(key, value);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "monarch");
        cmd.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        cmd.env("MONARCH_PANE", pane.to_string());
        cmd.env("MONARCH_SESSION", &env.session);
        cmd.env("MONARCH_SOCKET", &env.socket);
        for var in FOREIGN_VARS {
            cmd.env_remove(var);
        }
        cmd
    }
}

fn user_shell() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    fn env() -> PaneEnv {
        PaneEnv::new("main", "/tmp/m.sock")
    }

    #[test]
    fn extra_variables_are_set_but_never_override_monarchs() {
        let mut env = env();
        env.extra.insert("EDITOR".into(), "nvim".into());
        env.extra.insert("TERM".into(), "xterm-kitty".into());
        let cmd = PaneSpec::default().command(PaneId(1), &env);
        assert_eq!(cmd.get_env("EDITOR"), Some(OsStr::new("nvim")));
        assert_eq!(cmd.get_env("TERM"), Some(OsStr::new("xterm-256color")));
    }

    #[test]
    fn environment_is_honest_and_identifies_the_pane() {
        let cmd = PaneSpec::default().command(PaneId(7), &env());
        assert_eq!(cmd.get_env("TERM"), Some(OsStr::new("xterm-256color")));
        assert_eq!(cmd.get_env("TERM_PROGRAM"), Some(OsStr::new("monarch")));
        assert_eq!(cmd.get_env("MONARCH_PANE"), Some(OsStr::new("p7")));
        assert_eq!(
            cmd.get_env("MONARCH_SOCKET"),
            Some(OsStr::new("/tmp/m.sock"))
        );
        assert_eq!(cmd.get_env("TMUX"), None);
    }

    #[test]
    fn argv_is_used_verbatim() {
        let spec = PaneSpec {
            argv: vec!["printf".into(), "%s".into(), "a b".into()],
            ..PaneSpec::default()
        };
        let argv = spec.command(PaneId(1), &env()).get_argv().clone();
        assert_eq!(argv, ["printf", "%s", "a b"]);
    }

    #[test]
    fn edit_passes_the_file_as_an_argument() {
        let spec = PaneSpec::edit("code --wait", "a b;rm x.rs", "/repo".into());
        assert_eq!(spec.argv[2], "code --wait \"$@\"");
        assert_eq!(spec.argv[4], "a b;rm x.rs", "never shell text");
        assert_eq!(spec.cwd.as_deref(), Some(std::path::Path::new("/repo")));
    }

    #[test]
    fn editors_open_at_a_line_the_way_each_takes_it() {
        let tail = |editor: &str| {
            let spec = PaneSpec::edit(editor, "a.rs", "/r".into()).at_line(editor, 42);
            spec.argv[4..].to_vec()
        };
        assert_eq!(tail("nvim"), ["+42", "a.rs"]);
        assert_eq!(tail("/usr/bin/vim -p"), ["+42", "a.rs"], "flags kept");
        assert_eq!(tail("hx"), ["a.rs:42"]);
        assert_eq!(tail("code --wait"), ["-g", "a.rs:42"]);
        assert_eq!(tail("nano"), ["+42", "a.rs"]);
    }

    #[test]
    fn shell_command_wraps_text_in_the_shell() {
        let spec = PaneSpec::shell_command("yes | head");
        assert_eq!(spec.argv[1..], ["-c".to_string(), "yes | head".into()]);
    }

    #[test]
    fn agent_panes_run_the_agent_and_remember_it() {
        let config = AgentConfig::for_agent(&AgentId::new("claude"));
        let spec = PaneSpec::agent(AgentId::new("claude"), &config);
        let agent = spec.agent.clone().expect("agent");
        assert_eq!(spec.argv, agent.launch_argv(&config));
        assert_eq!(spec.argv[0], "claude");
    }
}
