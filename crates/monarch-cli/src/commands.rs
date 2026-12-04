//! Routes a parsed [`Cli`] to the function that implements it.
//!
//! Commands write to an injected `Write` so they can be tested without
//! capturing the process's stdout.

mod agent;
mod attach;
mod auto_start;
mod config;
mod doctor;
mod hook;
mod keys;
mod kill;
mod ls;
mod new;
mod pane;
mod server;
mod setup;
mod tab;
mod view;

use std::io::Write;
use std::process::ExitCode;

use anyhow::bail;
use monarch_core::{Config, ConfigLoader};
use monarch_server::SocketPath;

use crate::hook::ApiClient;

use crate::{AttachArgs, Cli, Command};

/// Makes the config's agents (`[agents.<id>]`) the ones in effect, before
/// arguments naming agents are parsed. Hooks skip it: they run on every
/// agent event and never name one. A config that doesn't load is
/// reported by the command that reads it.
pub(crate) fn use_configured_agents() {
    if std::env::args().nth(1).as_deref() == Some("hook") {
        return;
    }
    if let Ok(loaded) = ConfigLoader::from_env().load() {
        monarch_core::AgentRegistry::set_current(loaded.config.registry());
    }
}

/// Styles `setup` and `doctor` reports in the config's theme, or the
/// default one when the config doesn't load.
fn painter(loaded: Option<&monarch_core::LoadedConfig>) -> crate::paint::Painter {
    let theme = loaded.map_or_else(monarch_core::Theme::dark, |l| {
        l.config.theme.resolve(None).0
    });
    crate::paint::Painter::for_stdout(theme)
}

/// Runs the command selected by `cli`, writing user-facing output to `out`.
pub(crate) fn dispatch(cli: Cli, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    if let Some(Command::Hook(cmd)) = cli.command {
        return Ok(hook::run(
            cmd,
            &hook::HookEnv::from_env(),
            std::io::stdin().lock(),
        ));
    }
    let loader = ConfigLoader::from_env();
    match cli.command {
        Some(Command::Hook(_)) => Ok(ExitCode::SUCCESS),
        Some(Command::Config(cmd)) => config::run(&cmd, &loader, out),
        Some(Command::Doctor(args)) => {
            let loaded = loader.load();
            let exe = std::env::current_exe().unwrap_or_default();
            let env = doctor::DoctorEnv::from_env();
            let found = doctor::findings(&env, loaded.as_ref().map_err(ToString::to_string), &exe);
            doctor::run(&found, &painter(loaded.as_ref().ok()), args.quiet, out)
        }
        Some(Command::Setup(cmd)) => setup_command(&cmd, &loader, out),
        Some(Command::Ls) => ls::run(out),
        Some(Command::Kill(args)) => kill::run(&args, out),
        Some(Command::Agent(cmd)) => agent::run(&cmd, &loader.load()?.config, out),
        Some(Command::Pane(cmd)) => pane::run(
            &cmd,
            &loader.load()?.config,
            &mut std::io::stdin().lock(),
            out,
        ),
        Some(Command::Tab(cmd)) => tab::run(&cmd, &loader.load()?.config, out),
        Some(Command::View(args)) => view::run(&args),
        Some(Command::Keys) => keys::run(&loader.load()?.config, out),
        Some(Command::Server(args)) => server::run(&args, &loader.load()?.config),
        Some(Command::New(args)) => new::run(&args, &loader.load()?, out),
        Some(Command::Attach(args)) => attach::run(&args, &loader.load()?, out),
        None => attach_named(cli.session, &loader, out),
    }
}

/// A bare `monarch [SESSION]`: attaches to `session`, unless it looks like
/// a mistyped command.
fn attach_named(
    session: Option<String>,
    loader: &ConfigLoader,
    out: &mut dyn Write,
) -> anyhow::Result<ExitCode> {
    attach::refuse_near_command(session.as_deref())?;
    let args = AttachArgs {
        session,
        ..AttachArgs::default()
    };
    attach::run(&args, &loader.load()?, out)
}

/// A client for `session`'s running server.
pub(crate) fn connect(session: &str) -> anyhow::Result<ApiClient> {
    let socket = SocketPath::for_session(session)?;
    match ApiClient::connect(&socket) {
        Ok(client) => Ok(client),
        Err(_) => bail!("no session named {session:?} is running (see `monarch ls`)"),
    }
}

/// `result`, with a server too old to know the method (`command`, as
/// typed) named as such.
pub(crate) fn older<T>(result: anyhow::Result<T>, command: &str) -> anyhow::Result<T> {
    match result {
        Err(e) if e.to_string().contains("unknown method") => {
            bail!("that session runs an older Monarch without `monarch {command}`")
        }
        other => other,
    }
}

/// The session a command means: the one named, else the one it runs
/// inside, else the configured default.
pub(crate) fn session_name(named: Option<String>, config: &Config) -> String {
    let inside = std::env::var("MONARCH_PANE")
        .is_ok()
        .then(|| std::env::var("MONARCH_SESSION").ok())
        .flatten();
    named
        .or(inside)
        .unwrap_or_else(|| config.session.default_name.clone())
}

/// `monarch setup`: asks about the project picker's folders only when both
/// ends are a terminal.
fn setup_command(
    cmd: &crate::SetupCommand,
    loader: &ConfigLoader,
    out: &mut dyn std::io::Write,
) -> anyhow::Result<ExitCode> {
    use std::io::IsTerminal;
    let painter = painter(loader.load().ok().as_ref());
    let env = setup::SetupEnv::from_env();
    let config = loader.path()?;
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let mut stdin = std::io::stdin().lock();
    let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let projects = setup::ProjectsStep {
        config: &config,
        home: home.as_deref(),
        given: cmd.project_roots.as_deref(),
        input: terminal.then_some(&mut stdin as &mut dyn std::io::BufRead),
        stamp: env.stamp,
    };
    setup::run(cmd.args, &env, projects, &painter, out)
}
