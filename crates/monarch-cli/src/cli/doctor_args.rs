//! Arguments for `monarch doctor`.

use clap::Args;

/// How much `monarch doctor` reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Args)]
pub struct DoctorArgs {
    /// Only what needs attention (warnings and problems, with their fixes)
    /// and a one-line verdict; no header, nothing that's fine.
    #[arg(long, short)]
    pub quiet: bool,
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use crate::{Cli, Command};

    #[test]
    fn parses_quiet() {
        let cli = Cli::try_parse_from(["monarch", "doctor", "--quiet"]).expect("parses");
        assert!(matches!(cli.command, Some(Command::Doctor(args)) if args.quiet));
        let cli = Cli::try_parse_from(["monarch", "doctor"]).expect("parses");
        assert!(matches!(cli.command, Some(Command::Doctor(args)) if !args.quiet));
        assert!(Cli::try_parse_from(["monarch", "doctor", "--loud"]).is_err());
    }
}
