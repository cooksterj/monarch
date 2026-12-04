//! `monarch setup`'s question about `[projects].roots`: the folders whose
//! git repositories the project picker lists even with no pane open.
//!
//! Given `--project-roots`, it writes them. Otherwise, the first time and
//! only at a terminal, it asks, suggesting folders that hold repositories;
//! the answer (even "none") is written so it isn't asked again. Comments
//! and the rest of the config file are kept.

use std::io::BufRead;
use std::path::{Path, PathBuf};

use anyhow::Context;
use monarch_core::ProjectsConfig;
use toml_edit::{Array, DocumentMut, Item, Table, value};

use super::setup_report::SetupReport;
use crate::SetupArgs;
use crate::setup::{ChangeKind, ConfigFile};

/// Folders under home people keep repositories in, checked for a
/// suggestion.
const USUAL: [&str; 11] = [
    "src",
    "code",
    "dev",
    "git",
    "repos",
    "projects",
    "Projects",
    "Projects/repos",
    "Developer",
    "work",
    "workspace",
];

/// What the step needs to know.
pub(crate) struct ProjectsStep<'a> {
    /// Monarch's config file.
    pub config: &'a Path,
    /// The home directory, for `~` and suggestions.
    pub home: Option<&'a Path>,
    /// `--project-roots`, if given.
    pub given: Option<&'a str>,
    /// Where answers are read when asking; `None`: not at a terminal.
    pub input: Option<&'a mut dyn BufRead>,
    /// Distinguishes this run's backup.
    pub stamp: u64,
}

impl<'a> ProjectsStep<'a> {
    /// A step that neither asks nor is given roots, for tests of the rest
    /// of setup: it only reports.
    #[cfg(test)]
    pub fn quiet(config: &'a Path) -> Self {
        Self {
            config,
            home: None,
            given: None,
            input: None,
            stamp: 1,
        }
    }

    /// Sets, asks about, or reports `[projects].roots`.
    pub fn run(mut self, args: SetupArgs, report: &mut SetupReport<'_>) -> anyhow::Result<()> {
        if args.uninstall {
            return Ok(());
        }
        let file = ConfigFile::read(self.config)?;
        let mut doc: DocumentMut = file
            .text
            .as_deref()
            .unwrap_or("")
            .parse()
            .with_context(|| format!("{} isn't valid TOML", self.config.display()))?;
        report.section("Projects", self.config)?;
        let current = current_roots(&doc);
        let roots = match (self.given, &current) {
            (Some(text), _) => parse(text),
            (None, Some(roots)) => return Ok(report.text(&format!("roots {}", shown(roots)))?),
            (None, None) => match self.ask(args, report)? {
                Some(roots) => roots,
                None => return Ok(()),
            },
        };
        let kind = match &current {
            Some(old) if *old == roots => ChangeKind::Unchanged,
            Some(_) => ChangeKind::Updated,
            None => ChangeKind::Added,
        };
        report.setting(kind, &format!("roots {}", shown(&roots)))?;
        missing(&roots, self.home, report)?;
        if kind.edits() && !args.dry_run {
            set_roots(&mut doc, &roots);
            if let Some(backup) = file.replace(&doc.to_string(), self.stamp)? {
                report.backup(&backup)?;
            }
        }
        Ok(())
    }

    /// Asks at a terminal; `None` when not at one, or on a dry run.
    fn ask(
        &mut self,
        args: SetupArgs,
        report: &mut SetupReport<'_>,
    ) -> anyhow::Result<Option<Vec<String>>> {
        let tip = "not set: monarch setup --project-roots ~/src lists the repositories in ~/src";
        let Some(input) = self.input.as_deref_mut().filter(|_| !args.dry_run) else {
            return Ok(report.text(tip).map(|()| None)?);
        };
        let suggested = suggest(self.home);
        report.text("The project picker (prefix s) can list every git repository in folders")?;
        report.text("you choose, even ones with no pane open. Separate folders with commas;")?;
        report.text("- for none.")?;
        let default = suggested.join(", ");
        let answer = report.ask(&format!("Folders [{default}]"), input)?;
        Ok(Some(match answer.trim() {
            "" if suggested.is_empty() => Vec::new(),
            "" => suggested,
            text => parse(text),
        }))
    }
}

/// The roots the file sets, if it sets them (even to none).
fn current_roots(doc: &DocumentMut) -> Option<Vec<String>> {
    let roots = doc.get("projects")?.get("roots")?.as_array()?;
    Some(
        roots
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
    )
}

/// Writes `roots` into `[projects]`, making the table if needed.
fn set_roots(doc: &mut DocumentMut, roots: &[String]) {
    if !doc.contains_table("projects") {
        doc.insert("projects", Item::Table(Table::new()));
    }
    let array: Array = roots.iter().map(String::as_str).collect();
    doc["projects"]["roots"] = value(array);
}

/// Folders from a comma-separated answer; `-` or `none` is none.
fn parse(text: &str) -> Vec<String> {
    let text = text.trim();
    if text == "-" || text.eq_ignore_ascii_case("none") {
        return Vec::new();
    }
    text.split(',')
        .map(|s| s.trim().trim_end_matches('/').to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The usual folders under `home` that hold at least one repository, as
/// `~/…`.
fn suggest(home: Option<&Path>) -> Vec<String> {
    let Some(home) = home else {
        return Vec::new();
    };
    USUAL
        .iter()
        .filter(|dir| !ProjectsConfig::repos_in(&home.join(dir)).is_empty())
        .map(|dir| format!("~/{dir}"))
        .collect()
}

/// Notes each root that isn't a folder yet: kept, it lists nothing.
fn missing(
    roots: &[String],
    home: Option<&Path>,
    report: &mut SetupReport<'_>,
) -> anyhow::Result<()> {
    let config = ProjectsConfig {
        roots: roots.iter().map(PathBuf::from).collect(),
        ..ProjectsConfig::default()
    };
    for (root, path) in roots.iter().zip(config.expanded_roots(home)) {
        if !path.is_dir() {
            report.note(&format!(
                "{root} isn't a folder yet: it lists nothing until it is"
            ))?;
        }
    }
    Ok(())
}

fn shown(roots: &[String]) -> String {
    if roots.is_empty() {
        "none".to_owned()
    } else {
        roots.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Cursor;

    use super::*;
    use crate::paint::Painter;

    /// Runs the step in `home` with `given`, answering `typed` if asked;
    /// returns the report and the config file.
    fn step(
        home: &Path,
        given: Option<&str>,
        typed: Option<&str>,
        args: SetupArgs,
    ) -> (String, String) {
        let config = home.join(".config/monarch/config.toml");
        let mut input = typed.map(|t| Cursor::new(format!("{t}\n")));
        let painter = Painter::plain();
        let mut out = Vec::new();
        let mut report = SetupReport::new(&painter, &mut out, args);
        ProjectsStep {
            config: &config,
            home: Some(home),
            given,
            input: input.as_mut().map(|c| c as &mut dyn BufRead),
            stamp: 1,
        }
        .run(args, &mut report)
        .expect("runs");
        let text = String::from_utf8(out).expect("utf-8");
        (text, fs::read_to_string(&config).unwrap_or_default())
    }

    fn home_with_repos() -> tempfile::TempDir {
        let home = tempfile::tempdir().expect("home");
        fs::create_dir_all(home.path().join("src/app/.git")).expect("repo");
        fs::create_dir_all(home.path().join("work")).expect("no repos");
        home
    }

    #[test]
    fn asks_once_suggesting_folders_with_repositories() {
        let home = home_with_repos();
        let (text, config) = step(home.path(), None, Some(""), SetupArgs::default());
        assert!(text.contains("Folders [~/src]"), "{text}");
        assert!(config.contains(r#"roots = ["~/src"]"#), "{config}");
        let (again, _) = step(home.path(), None, None, SetupArgs::default());
        assert!(
            again.contains("~/src") && !again.contains("Folders ["),
            "not asked twice: {again}"
        );
    }

    #[test]
    fn none_is_remembered_and_typed_folders_are_kept() {
        let home = home_with_repos();
        let (_, config) = step(home.path(), None, Some("-"), SetupArgs::default());
        assert!(config.contains("roots = []"), "{config}");
        let (text, config) = step(
            home.path(),
            Some("~/work/, ~/gone"),
            None,
            SetupArgs::default(),
        );
        assert!(
            config.contains(r#"roots = ["~/work", "~/gone"]"#),
            "{config}"
        );
        assert!(text.contains("~/gone isn't a folder yet"), "{text}");
        assert!(text.contains("backup"), "the old file is kept: {text}");
    }

    #[test]
    fn the_rest_of_the_config_survives() {
        let home = home_with_repos();
        let path = home.path().join(".config/monarch/config.toml");
        fs::create_dir_all(path.parent().expect("dir")).expect("mkdir");
        fs::write(&path, "# mine\n[projects]\nworktree_root = \"/wt\"\n").expect("write");
        let (_, config) = step(home.path(), Some("~/src"), None, SetupArgs::default());
        assert!(
            config.starts_with("# mine\n[projects]\nworktree_root = \"/wt\"\n"),
            "{config}"
        );
        let loaded = monarch_core::ConfigLoader::at(&path)
            .load()
            .expect("still parses");
        assert_eq!(loaded.config.projects.roots, [PathBuf::from("~/src")]);
    }

    #[test]
    fn nothing_is_asked_or_written_off_a_terminal_on_a_dry_run_or_uninstalling() {
        let home = home_with_repos();
        let (text, config) = step(home.path(), None, None, SetupArgs::default());
        assert!(
            text.contains("--project-roots") && config.is_empty(),
            "{text}"
        );
        let dry = SetupArgs {
            dry_run: true,
            ..SetupArgs::default()
        };
        let (text, config) = step(home.path(), Some("~/src"), None, dry);
        assert!(text.contains("would add") && config.is_empty(), "{text}");
        let remove = SetupArgs {
            uninstall: true,
            ..SetupArgs::default()
        };
        assert_eq!(
            step(home.path(), Some("~/src"), None, remove),
            (String::new(), String::new())
        );
    }
}
