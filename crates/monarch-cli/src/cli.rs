//! The argument grammar for the `monarch` binary.

mod agent_command;
mod attach_args;
mod doctor_args;
mod explain_args;
mod hook_command;
mod kill_args;
mod new_args;
mod pane_command;
mod read_args;
mod rename_args;
mod send_args;
mod server_args;
mod setup_args;
mod setup_command;
mod tab_command;
mod view_args;
mod wait_args;

use clap::{Parser, Subcommand};

pub use agent_command::AgentCommand;
pub use attach_args::AttachArgs;
pub use doctor_args::DoctorArgs;
pub use explain_args::ExplainArgs;
pub use hook_command::HookCommand;
pub use kill_args::KillArgs;
pub use new_args::NewArgs;
pub use pane_command::PaneCommand;
pub use read_args::ReadArgs;
pub use rename_args::RenameArgs;
pub use send_args::SendArgs;
pub use server_args::ServerArgs;
pub use setup_args::SetupArgs;
pub use setup_command::SetupCommand;
pub use tab_command::TabCommand;
pub use view_args::ViewArgs;
pub use wait_args::WaitArgs;

/// An attention-first terminal multiplexer for AI coding agents.
#[derive(Debug, Parser)]
#[command(
    name = "monarch",
    version,
    about,
    propagate_version = true,
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    /// The command to run; with none, Monarch attaches to a session.
    #[command(subcommand)]
    pub command: Option<Command>,
    /// The session to attach to, started if it isn't running (`monarch
    /// work` is `monarch attach -s work`); defaults to
    /// `[session].default_name` (`main`).
    #[arg(value_name = "SESSION")]
    pub session: Option<String>,
}

/// Top-level commands. New commands are added milestone by milestone.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Attach to a session, starting its server if needed.
    Attach(AttachArgs),
    /// Make a git worktree for a branch and open a tab in it, optionally
    /// running an agent.
    New(NewArgs),
    /// List running sessions: panes, tabs and whether one is attached.
    #[command(visible_alias = "list")]
    Ls,
    /// End a session: hang up its panes and stop its server. It is not
    /// restored afterwards.
    Kill(KillArgs),
    /// Ask a session about its agents.
    #[command(subcommand)]
    Agent(AgentCommand),
    /// Act on a session's panes: type into one.
    #[command(subcommand)]
    Pane(PaneCommand),
    /// Act on a session's tabs: name one.
    #[command(subcommand)]
    Tab(TabCommand),
    /// Show a file over this pane, highlighted, in the file viewer (run
    /// it inside Monarch).
    View(ViewArgs),
    /// Run a session server (normally started for you by `monarch`).
    Server(ServerArgs),
    /// List what each key after the prefix does.
    Keys,
    /// Install Monarch's hooks into Claude Code, Codex, Gemini CLI and GitHub Copilot, its plugin into OpenCode, and its skill into Claude Code and Codex (safe to re-run).
    Setup(SetupCommand),
    /// Check Monarch's setup: config, agent hooks, git, the terminal and
    /// running sessions, with a fix for each problem.
    Doctor(DoctorArgs),
    /// Report an agent's hook event to its pane (called by agents' hooks).
    #[command(subcommand)]
    Hook(HookCommand),
    /// Inspect or validate the configuration file.
    #[command(subcommand)]
    Config(ConfigCommand),
}

/// `monarch config …`
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print the path Monarch reads its config from.
    Path,
    /// Print the default configuration as TOML.
    Default,
    /// Validate the config file and report unknown keys.
    Check,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn grammar_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_config_check() {
        let cli = Cli::try_parse_from(["monarch", "config", "check"]).expect("parses");
        assert!(matches!(
            cli.command,
            Some(Command::Config(ConfigCommand::Check))
        ));
    }

    #[test]
    fn parses_attach_and_server() {
        let cli = Cli::try_parse_from(["monarch", "attach", "-s", "work"]).expect("parses");
        assert!(
            matches!(cli.command, Some(Command::Attach(a)) if a.session.as_deref() == Some("work"))
        );
        let cli = Cli::try_parse_from([
            "monarch", "server", "--pane", "htop", "--pane", "top", "--daemon",
        ])
        .expect("parses");
        let Some(Command::Server(args)) = cli.command else {
            panic!("not server");
        };
        assert_eq!(args.panes, ["htop", "top"]);
        assert!(args.daemon);
    }

    #[test]
    fn no_args_means_no_command() {
        let cli = Cli::try_parse_from(["monarch"]).expect("parses");
        assert!(cli.command.is_none() && cli.session.is_none());
    }

    #[test]
    fn a_bare_name_is_a_session_and_commands_still_win() {
        let cli = Cli::try_parse_from(["monarch", "concept"]).expect("parses");
        assert_eq!(cli.session.as_deref(), Some("concept"));
        assert!(cli.command.is_none());
        let ls = Cli::try_parse_from(["monarch", "ls"]).expect("parses");
        assert!(matches!(ls.command, Some(Command::Ls)) && ls.session.is_none());
        assert!(
            Cli::try_parse_from(["monarch", "concept", "extra"]).is_err(),
            "one name only"
        );
    }
}
