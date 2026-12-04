//! Monarch command-line interface: parses arguments and dispatches to a
//! command. Every command lives in its own file under `commands/`.

mod cli;
mod commands;
mod hook;
mod paint;
mod setup;

use std::process::ExitCode;

use clap::Parser;

pub use cli::{
    AgentCommand, AttachArgs, Cli, Command, ConfigCommand, DoctorArgs, ExplainArgs, HookCommand,
    KillArgs, NewArgs, PaneCommand, ReadArgs, RenameArgs, SendArgs, ServerArgs, SetupArgs,
    SetupCommand, TabCommand, ViewArgs, WaitArgs,
};

/// Parses `std::env::args` and runs the selected command.
pub fn run() -> ExitCode {
    commands::use_configured_agents();
    let cli = Cli::parse();
    let mut stdout = std::io::stdout().lock();
    match commands::dispatch(cli, &mut stdout) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("monarch: {err:#}");
            ExitCode::FAILURE
        }
    }
}
