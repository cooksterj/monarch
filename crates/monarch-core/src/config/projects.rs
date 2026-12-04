//! `[projects]`: where Monarch creates git worktrees, and where it finds
//! repositories for the project picker.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Project and worktree configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectsConfig {
    /// Root for new worktrees. `None` places them next to the repository as
    /// `<repo>-worktrees/<name>`.
    pub worktree_root: Option<PathBuf>,
    /// Folders whose git repositories the project picker lists even when
    /// no pane is open in them: each repository directly inside one.
    /// `~/` means the home directory.
    pub roots: Vec<PathBuf>,
}

impl ProjectsConfig {
    /// Where a worktree named `name` for the repository at `repo` goes.
    #[must_use]
    pub fn worktree_path(&self, repo: &Path, name: &str) -> PathBuf {
        let repo_name = repo
            .file_name()
            .map_or_else(|| "repo".into(), |n| n.to_string_lossy().into_owned());
        match &self.worktree_root {
            Some(root) => root.join(&repo_name).join(name),
            None => repo
                .with_file_name(format!("{repo_name}-worktrees"))
                .join(name),
        }
    }

    /// [`Self::roots`] with a leading `~` made `home`. A root that needs a
    /// home when there is none is left out.
    #[must_use]
    pub fn expanded_roots(&self, home: Option<&Path>) -> Vec<PathBuf> {
        self.roots
            .iter()
            .filter_map(|root| match root.strip_prefix("~") {
                Ok(rest) => home.map(|h| h.join(rest)),
                Err(_) => Some(root.clone()),
            })
            .collect()
    }

    /// The git repositories directly inside `root` (folders holding a
    /// `.git`), by name; none when `root` can't be read.
    #[must_use]
    pub fn repos_in(root: &Path) -> Vec<PathBuf> {
        let Ok(dir) = std::fs::read_dir(root) else {
            return Vec::new();
        };
        let mut repos: Vec<PathBuf> = dir
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.join(".git").exists())
            .collect();
        repos.sort();
        repos
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_places_worktrees_beside_repo() {
        let p = ProjectsConfig::default().worktree_path(Path::new("/src/monarch"), "feat");
        assert_eq!(p, Path::new("/src/monarch-worktrees/feat"));
    }

    #[test]
    fn custom_root_groups_by_repo() {
        let cfg = ProjectsConfig {
            worktree_root: Some("/wt".into()),
            ..ProjectsConfig::default()
        };
        let p = cfg.worktree_path(Path::new("/src/monarch"), "feat");
        assert_eq!(p, Path::new("/wt/monarch/feat"));
    }

    #[test]
    fn roots_expand_the_home_directory() {
        let cfg = ProjectsConfig {
            roots: vec!["~/src".into(), "/work".into(), "~".into(), "~x/y".into()],
            ..ProjectsConfig::default()
        };
        let home = Path::new("/home/me");
        assert_eq!(
            cfg.expanded_roots(Some(home)),
            [
                PathBuf::from("/home/me/src"),
                "/work".into(),
                "/home/me".into(),
                "~x/y".into()
            ],
            "only `~` and `~/…` mean home"
        );
        assert_eq!(
            cfg.expanded_roots(None),
            [PathBuf::from("/work"), "~x/y".into()]
        );
        assert!(
            ProjectsConfig::default()
                .expanded_roots(Some(home))
                .is_empty()
        );
    }

    #[test]
    fn roots_parse_from_toml() {
        let cfg: ProjectsConfig = toml::from_str(r#"roots = ["~/src"]"#).expect("parses");
        assert_eq!(cfg.roots, [PathBuf::from("~/src")]);
    }

    #[test]
    fn repositories_are_the_folders_with_git_directly_inside() {
        let dir = tempfile::tempdir().expect("dir");
        let root = dir.path();
        for repo in ["b-repo/.git", "a-repo/.git", "plain", "deep/nested/.git"] {
            std::fs::create_dir_all(root.join(repo)).expect("mkdir");
        }
        std::fs::create_dir_all(root.join("linked")).expect("mkdir");
        std::fs::write(root.join("linked/.git"), "gitdir: /elsewhere")
            .expect("a worktree's .git file");
        assert_eq!(
            ProjectsConfig::repos_in(root),
            [
                root.join("a-repo"),
                root.join("b-repo"),
                root.join("linked")
            ]
        );
        assert!(ProjectsConfig::repos_in(&root.join("missing")).is_empty());
    }
}
