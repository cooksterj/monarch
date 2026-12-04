//! `monarch setup`: installs (or removes) Monarch's hooks in each agent's
//! settings, leaving everything else in those files alone, and the skill
//! that teaches agents to use Monarch.
//!
//! Re-running is safe: hooks that are already right are not touched (Codex
//! remembers which hooks the user trusted), wrong paths are fixed in
//! place and duplicates dropped. Every write is preceded by a backup.

mod owned_setup;
mod projects_step;
mod setup_report;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;

use self::owned_setup::{plugin_file, setup_plugin, setup_skill};
pub(crate) use self::projects_step::ProjectsStep;
use self::setup_report::SetupReport;
use crate::paint::Painter;
use crate::setup::{
    Change, ClaudeSettings, CodexConfig, ConfigFile, CopilotHooks, HookConfig, HookLine,
};
use crate::{HookCommand, SetupArgs};

/// Where the agents keep their settings and what the hooks should run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SetupEnv {
    /// Claude Code's config directory (`~/.claude`).
    pub claude: PathBuf,
    /// Codex's home (`~/.codex`).
    pub codex: PathBuf,
    /// The shared agents directory (`~/.agents`), where Codex finds
    /// skills.
    pub agents: PathBuf,
    /// Gemini CLI's directory (`~/.gemini`).
    pub gemini: PathBuf,
    /// Copilot CLI's home (`~/.copilot`).
    pub copilot: PathBuf,
    /// OpenCode's config directory (`~/.config/opencode`).
    pub opencode: PathBuf,
    /// What hooks run: `monarch` when that is this binary, else its path.
    pub program: PathBuf,
    /// This binary's full path, through `PATH`'s entry when that finds it
    /// (a Homebrew link outlives upgrades): for OpenCode's background
    /// service, whose `PATH` may not.
    pub program_path: PathBuf,
    /// Distinguishes this run's backups.
    pub stamp: u64,
}

impl SetupEnv {
    /// Reads `HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`,
    /// `XDG_CONFIG_HOME`, `PATH` and this binary's location.
    pub fn from_env() -> Self {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let dir = |var: &str, default: &str| {
            // Set but empty counts as unset.
            let set = std::env::var_os(var).filter(|v| !v.is_empty());
            set.map_or_else(|| home.join(default), PathBuf::from)
        };
        let exe = std::env::current_exe()
            .and_then(|p| p.canonicalize())
            .unwrap_or_else(|_| PathBuf::from("monarch"));
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH);
        let (program, program_path) = program(&exe, std::env::var_os("PATH").as_deref());
        Self {
            claude: dir("CLAUDE_CONFIG_DIR", ".claude"),
            codex: dir("CODEX_HOME", ".codex"),
            agents: home.join(".agents"),
            gemini: home.join(".gemini"),
            copilot: dir("COPILOT_HOME", ".copilot"),
            opencode: dir("XDG_CONFIG_HOME", ".config").join("opencode"),
            program,
            program_path,
            stamp: stamp.map_or(0, |d| d.as_secs()),
        }
    }

    /// `agent`'s settings directory and file.
    pub(crate) fn files(&self, agent: HookCommand) -> (&Path, PathBuf) {
        match agent {
            HookCommand::Claude => (&self.claude, self.claude.join("settings.json")),
            HookCommand::Codex => (&self.codex, self.codex.join("config.toml")),
            HookCommand::Gemini => (&self.gemini, self.gemini.join("settings.json")),
            // A file of Monarch's own among the user-level hook files.
            HookCommand::Copilot => (&self.copilot, self.copilot.join("hooks/monarch.json")),
            // A plugin of Monarch's own, loaded from the global plugins.
            HookCommand::OpenCode => (&self.opencode, self.opencode.join("plugins/monarch.js")),
        }
    }

    /// The directory `agent` finds user skills in; `None` for agents
    /// Monarch doesn't install its skill for.
    pub(crate) fn skills(&self, agent: HookCommand) -> Option<PathBuf> {
        match agent {
            HookCommand::Claude => Some(self.claude.join("skills")),
            HookCommand::Codex => Some(self.agents.join("skills")),
            HookCommand::Gemini | HookCommand::Copilot | HookCommand::OpenCode => None,
        }
    }
}

/// How hooks run this binary (`exe`), and its full path: `monarch` and
/// `path`'s entry when the first `monarch` on `path` is `exe`, else `exe`
/// both ways.
fn program(exe: &Path, path: Option<&std::ffi::OsStr>) -> (PathBuf, PathBuf) {
    let first = path
        .into_iter()
        .flat_map(std::env::split_paths)
        .map(|dir| dir.join("monarch"))
        .find(|p| p.is_file());
    match first {
        Some(found) if found.canonicalize().ok().as_deref() == Some(exe) => {
            (PathBuf::from("monarch"), found)
        }
        _ => (exe.to_owned(), exe.to_owned()),
    }
}

/// Sets up every installed agent; reports each, and fails if any did.
pub(crate) fn run(
    args: SetupArgs,
    env: &SetupEnv,
    projects: ProjectsStep<'_>,
    painter: &Painter,
    out: &mut dyn Write,
) -> anyhow::Result<ExitCode> {
    let mut report = SetupReport::new(painter, out, args);
    report.start()?;
    for agent in HookCommand::ALL {
        if let Err(e) = setup_agent(agent, args, env, &mut report) {
            report.failed(&format!("{e:#}"))?;
        }
    }
    if let Err(e) = projects.run(args, &mut report) {
        report.note(&format!("project roots not set: {e:#}"))?;
    }
    Ok(if report.finish()? {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn setup_agent(
    agent: HookCommand,
    args: SetupArgs,
    env: &SetupEnv,
    report: &mut SetupReport<'_>,
) -> anyhow::Result<()> {
    let (dir, path) = env.files(agent);
    if !dir.is_dir() {
        report.absent(agent, dir)?;
        return Ok(());
    }
    // The plugin's own line names its file.
    let shown = if agent == HookCommand::OpenCode {
        dir
    } else {
        &path
    };
    report.agent(agent, shown)?;
    let edited = if agent == HookCommand::OpenCode {
        setup_plugin(args, env, report)?
    } else {
        setup_hooks(agent, args, env, report)?
    };
    setup_skill(agent, args, env, report)?;
    let installed = edited && !args.dry_run && !args.uninstall;
    match after_install(agent).filter(|_| installed) {
        Some(note) => Ok(report.note(note)?),
        None => Ok(()),
    }
}

/// Installs or removes Monarch's hooks in `agent`'s settings file;
/// whether anything changed.
fn setup_hooks(
    agent: HookCommand,
    args: SetupArgs,
    env: &SetupEnv,
    report: &mut SetupReport<'_>,
) -> anyhow::Result<bool> {
    let path = env.files(agent).1;
    let file = ConfigFile::read(&path)?;
    let mut config =
        parse(agent, file.text.as_deref()).with_context(|| path.display().to_string())?;
    let changes = if args.uninstall {
        config.uninstall(agent)
    } else {
        config.install(&HookLine::new(&env.program, agent))
    };
    report.changes(&changes)?;
    let edited = changes.iter().any(|c| c.kind.edits());
    if edited
        && !args.dry_run
        && let Some(backup) = file.replace(&config.render(), env.stamp)?
    {
        report.backup(&backup)?;
    }
    Ok(edited)
}

/// What the user does next for `agent`'s new hooks to run.
fn after_install(agent: HookCommand) -> Option<&'static str> {
    match agent {
        HookCommand::Codex => {
            Some("Codex asks you to trust new or changed hooks: open /hooks in Codex")
        }
        HookCommand::Gemini | HookCommand::Copilot => {
            Some("restart it: hooks are read when it starts")
        }
        HookCommand::OpenCode => {
            Some("restart OpenCode's background service to load it: opencode service restart")
        }
        HookCommand::Claude => None,
    }
}

/// What `monarch setup` would change for `agent`, without writing:
/// `None` when the agent isn't installed.
///
/// # Errors
/// Its settings file can't be read or parsed.
pub(crate) fn plan(agent: HookCommand, env: &SetupEnv) -> anyhow::Result<Option<Vec<Change>>> {
    let (dir, path) = env.files(agent);
    if !dir.is_dir() {
        return Ok(None);
    }
    if agent == HookCommand::OpenCode {
        let kind = plugin_file(env)?.plan(false);
        return Ok(Some(vec![Change::new("plugin", kind)]));
    }
    let file = ConfigFile::read(&path)?;
    let mut config =
        parse(agent, file.text.as_deref()).with_context(|| path.display().to_string())?;
    Ok(Some(config.install(&HookLine::new(&env.program, agent))))
}

fn parse(agent: HookCommand, text: Option<&str>) -> anyhow::Result<Box<dyn HookConfig>> {
    Ok(match agent {
        // Gemini CLI's settings take Claude Code's hooks shape.
        HookCommand::Claude | HookCommand::Gemini => Box::new(ClaudeSettings::parse(text)?),
        HookCommand::Codex => Box::new(CodexConfig::parse(text)?),
        HookCommand::Copilot => Box::new(CopilotHooks::parse(text)?),
        HookCommand::OpenCode => anyhow::bail!("OpenCode takes a plugin, not hooks"),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn env(home: &Path) -> SetupEnv {
        SetupEnv {
            claude: home.join(".claude"),
            codex: home.join(".codex"),
            agents: home.join(".agents"),
            gemini: home.join(".gemini"),
            copilot: home.join(".copilot"),
            opencode: home.join(".config/opencode"),
            program: PathBuf::from("/opt/monarch"),
            program_path: PathBuf::from("/opt/monarch"),
            stamp: 1,
        }
    }

    fn run_with(args: SetupArgs, env: &SetupEnv) -> (String, ExitCode) {
        let mut out = Vec::new();
        let config = env.agents.with_file_name("config.toml");
        let projects = ProjectsStep::quiet(&config);
        let code = run(args, env, projects, &Painter::plain(), &mut out).expect("runs");
        (String::from_utf8(out).expect("utf8"), code)
    }

    #[test]
    fn gemini_and_copilot_get_hooks_and_no_skill() {
        let home = tempfile::tempdir().expect("dir");
        let env = env(home.path());
        fs::create_dir(&env.gemini).expect("gemini dir");
        fs::create_dir(&env.copilot).expect("copilot dir");
        let (text, code) = run_with(SetupArgs::default(), &env);
        assert_eq!(code, ExitCode::SUCCESS, "{text}");
        assert!(text.contains("restart it"), "{text}");
        let gemini = fs::read_to_string(env.gemini.join("settings.json")).expect("written");
        let gemini: serde_json::Value = serde_json::from_str(&gemini).expect("json");
        let hook = &gemini["hooks"]["AfterAgent"][0]["hooks"][0];
        assert_eq!(
            (hook["command"].as_str(), hook["timeout"].as_u64()),
            (Some("/opt/monarch hook gemini"), Some(5000))
        );
        let copilot = fs::read_to_string(env.copilot.join("hooks/monarch.json")).expect("written");
        assert!(
            copilot.contains("\"/opt/monarch hook copilot\""),
            "{copilot}"
        );
        assert!(!text.contains("skill"), "no skill for either: {text}");
        let (undo, _) = run_with(
            SetupArgs {
                uninstall: true,
                ..SetupArgs::default()
            },
            &env,
        );
        assert!(undo.contains("removed"), "{undo}");
    }

    #[test]
    fn opencode_gets_a_plugin_naming_this_binary_in_full() {
        let home = tempfile::tempdir().expect("dir");
        let mut env = env(home.path());
        env.program = PathBuf::from("monarch");
        env.program_path = PathBuf::from("/opt/homebrew/bin/monarch");
        fs::create_dir_all(&env.opencode).expect("opencode dir");
        let (text, code) = run_with(SetupArgs::default(), &env);
        assert_eq!(code, ExitCode::SUCCESS, "{text}");
        assert!(text.contains("+ added        plugin "), "{text}");
        assert!(text.contains("opencode service restart"), "{text}");
        let plugin = env.opencode.join("plugins/monarch.js");
        let written = fs::read_to_string(&plugin).expect("written");
        assert!(written.contains(r#"const MONARCH = "/opt/homebrew/bin/monarch""#));
        assert_eq!(
            plan(HookCommand::OpenCode, &env).expect("plan"),
            Some(vec![Change::new(
                "plugin",
                crate::setup::ChangeKind::Unchanged
            )])
        );
        let (again, _) = run_with(SetupArgs::default(), &env);
        assert!(again.contains("= unchanged    plugin "), "{again}");
        let (undo, _) = run_with(
            SetupArgs {
                uninstall: true,
                ..SetupArgs::default()
            },
            &env,
        );
        assert!(undo.contains("− removed      plugin "), "{undo}");
        assert!(!plugin.exists() && env.opencode.join("plugins").is_dir());
    }

    #[test]
    fn installs_then_finds_nothing_to_do() {
        let home = tempfile::tempdir().expect("dir");
        let env = env(home.path());
        fs::create_dir(&env.claude).expect("claude dir");
        let (text, code) = run_with(SetupArgs::default(), &env);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(
            text.contains("+ added        13 hooks\n          SessionStart, UserPromptSubmit"),
            "{text}"
        );
        assert!(text.contains("Codex           not installed"), "{text}");
        assert!(text.contains("+ added        skill "), "{text}");
        assert!(env.claude.join("skills/monarch/SKILL.md").is_file());
        assert!(
            !env.agents.exists(),
            "Codex isn't installed: no skill for it"
        );
        let written = fs::read_to_string(env.claude.join("settings.json")).expect("written");
        assert!(written.contains("\"command\": \"/opt/monarch hook claude\""));
        let (again, _) = run_with(SetupArgs::default(), &env);
        assert!(again.contains("= unchanged    13 hooks"), "{again}");
        assert!(again.contains("= unchanged    skill "), "{again}");
        assert!(!again.contains("backup"), "nothing written: {again}");
    }

    #[test]
    fn dry_runs_write_nothing_and_uninstall_backs_up() {
        let home = tempfile::tempdir().expect("dir");
        let env = env(home.path());
        fs::create_dir(&env.codex).expect("codex dir");
        let dry = SetupArgs {
            dry_run: true,
            ..SetupArgs::default()
        };
        let (text, _) = run_with(dry, &env);
        assert!(
            text.contains("would add") && !env.codex.join("config.toml").exists(),
            "{text}"
        );
        assert!(text.contains("+ would add    skill "), "{text}");
        assert!(!env.agents.exists(), "a dry run writes no skill");
        let (text, _) = run_with(SetupArgs::default(), &env);
        assert!(text.contains("open /hooks in Codex"), "{text}");
        let remove = SetupArgs {
            uninstall: true,
            ..SetupArgs::default()
        };
        let (text, _) = run_with(remove, &env);
        assert!(
            text.contains("removed") && text.contains("config.toml.monarch-backup-1"),
            "{text}"
        );
        assert!(text.contains("− removed      skill "), "{text}");
        assert!(!env.agents.join("skills/monarch").exists(), "skill removed");
        assert_eq!(
            fs::read_to_string(env.codex.join("config.toml")).expect("file"),
            ""
        );
    }

    #[test]
    fn a_broken_file_fails_that_agent_only() {
        let home = tempfile::tempdir().expect("dir");
        let env = env(home.path());
        fs::create_dir(&env.claude).expect("claude dir");
        fs::create_dir(&env.codex).expect("codex dir");
        fs::write(env.claude.join("settings.json"), "{ broken").expect("write");
        let (text, code) = run_with(SetupArgs::default(), &env);
        assert_eq!(code, ExitCode::FAILURE);
        assert!(text.contains("settings.json: not valid JSON"), "{text}");
        assert!(
            text.contains("+ added        11 hooks"),
            "Codex still set up: {text}"
        );
    }

    #[test]
    fn bare_monarch_only_when_path_finds_this_binary() {
        let dir = tempfile::tempdir().expect("dir");
        let exe = dir.path().join("monarch");
        fs::write(&exe, "").expect("write");
        let exe = exe.canonicalize().expect("canonical");
        let path = std::env::join_paths([dir.path()]).expect("path");
        let entry = dir.path().join("monarch");
        assert_eq!(
            program(&exe, Some(&path)),
            (PathBuf::from("monarch"), entry)
        );
        let other = Path::new("/elsewhere/monarch");
        assert_eq!(
            program(other, Some(&path)),
            (other.to_owned(), other.to_owned())
        );
        assert_eq!(program(&exe, None), (exe.clone(), exe));
    }
}
