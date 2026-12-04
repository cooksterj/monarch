//! `monarch setup`'s command line: what to do to the agents' hooks, and
//! the project picker's folders.

use clap::Args;

use super::SetupArgs;

/// Everything `monarch setup` takes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Args)]
pub struct SetupCommand {
    /// What to do to the agents' hook settings.
    #[command(flatten)]
    pub args: SetupArgs,
    /// Folders, separated by commas, whose git repositories the project
    /// picker (prefix s) lists: written to `[projects].roots` without
    /// asking. `-` records that you want none.
    #[arg(long, value_name = "FOLDERS")]
    pub project_roots: Option<String>,
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use crate::{Cli, Command};

    #[test]
    fn parses_project_roots() {
        let cli = Cli::try_parse_from(["monarch", "setup", "--project-roots", "~/src,~/work"])
            .expect("parses");
        let Some(Command::Setup(cmd)) = cli.command else {
            panic!("not setup");
        };
        assert_eq!(cmd.project_roots.as_deref(), Some("~/src,~/work"));
        assert!(!cmd.args.dry_run);
        let bare = Cli::try_parse_from(["monarch", "setup"]).expect("parses");
        let Some(Command::Setup(cmd)) = bare.command else {
            panic!("not setup");
        };
        assert_eq!(cmd.project_roots, None, "not given: asked, or left alone");
    }
}
