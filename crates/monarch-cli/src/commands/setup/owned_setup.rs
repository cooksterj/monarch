//! The files `monarch setup` owns outright, rather than editing: the
//! skill it gives Claude Code and Codex, and its OpenCode plugin.

use crate::HookCommand;
use crate::SetupArgs;
use crate::setup::{ChangeKind, OwnedFile, opencode_plugin};

use super::SetupEnv;
use super::setup_report::SetupReport;

/// Monarch's OpenCode plugin as this binary writes it, where OpenCode
/// loads it from.
pub(super) fn plugin_file(env: &SetupEnv) -> anyhow::Result<OwnedFile> {
    let path = env.files(HookCommand::OpenCode).1;
    OwnedFile::read(&path, opencode_plugin(&env.program_path))
}

/// Installs, updates or removes the OpenCode plugin; whether it changed.
pub(super) fn setup_plugin(
    args: SetupArgs,
    env: &SetupEnv,
    report: &mut SetupReport<'_>,
) -> anyhow::Result<bool> {
    let plugin = plugin_file(env)?;
    apply(&plugin, "plugin", args, env, report)
}

/// Installs, updates or removes Monarch's skill for `agent`.
pub(super) fn setup_skill(
    agent: HookCommand,
    args: SetupArgs,
    env: &SetupEnv,
    report: &mut SetupReport<'_>,
) -> anyhow::Result<()> {
    let Some(dir) = env.skills(agent) else {
        return Ok(());
    };
    let skill = OwnedFile::skill(&dir)?;
    if args.uninstall && skill.plan(true) == ChangeKind::Unchanged {
        return Ok(());
    }
    apply(&skill, "skill", args, env, report).map(|_| ())
}

/// Reports what installing (or removing) `file` does, and does it unless
/// this is a dry run; whether it changed.
fn apply(
    file: &OwnedFile,
    what: &str,
    args: SetupArgs,
    env: &SetupEnv,
    report: &mut SetupReport<'_>,
) -> anyhow::Result<bool> {
    let kind = file.plan(args.uninstall);
    report.owned(kind, what, file.path())?;
    if kind.edits()
        && !args.dry_run
        && let Some(backup) = file.apply(kind, env.stamp)?
    {
        report.backup(&backup)?;
    }
    Ok(kind.edits())
}
