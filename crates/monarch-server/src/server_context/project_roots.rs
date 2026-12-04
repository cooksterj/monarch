//! Repositories in `[projects].roots` for the project picker: every git
//! repository directly inside a root, listed after those with panes.

use std::path::Path;

use monarch_core::ProjectsConfig;
use monarch_proto::WorktreeEntry;

use super::ServerContext;

impl ServerContext {
    /// The worktrees of each repository directly inside `roots` that
    /// `listed` doesn't have yet, root by root and by name. Runs `git
    /// worktree list` once per repository but no `git status`: a root can
    /// hold dozens, and the picker should open at once.
    pub(super) fn root_worktrees(
        &self,
        roots: &[String],
        listed: &[WorktreeEntry],
    ) -> Vec<WorktreeEntry> {
        let mut out: Vec<WorktreeEntry> = Vec::new();
        for repo in roots
            .iter()
            .flat_map(|root| ProjectsConfig::repos_in(Path::new(root)))
        {
            let list = self.worktrees.list(&repo);
            let Some((main, _)) = list.first() else {
                continue;
            };
            let main = main.to_string_lossy();
            if listed.iter().chain(&out).any(|e| e.path == main) {
                continue;
            }
            let project = Path::new(main.as_ref()).file_name();
            let project = project.map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let entries = list
                .iter()
                .enumerate()
                .map(|(i, (path, branch))| WorktreeEntry {
                    project: project.clone(),
                    path: path.to_string_lossy().into_owned(),
                    branch: branch.clone(),
                    main: i == 0,
                    panes: Vec::new(),
                    status: None,
                });
            out.extend(entries.collect::<Vec<_>>());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use monarch_proto::PanePlace;

    use super::*;
    use crate::test_support::{FakePane, context};
    use crate::{GitRunner, PaneSpec, WorktreeManager};

    /// Each repository is its own main checkout, except `app`, whose main
    /// checkout is `/src/app` where a pane works.
    struct PerRepo;

    impl GitRunner for PerRepo {
        fn run(&self, dir: &Path, args: &[&str]) -> Option<String> {
            let main = if dir.ends_with("app") || dir == Path::new("/src/app") {
                "/src/app".into()
            } else {
                dir.to_string_lossy().into_owned()
            };
            match args {
                ["worktree", "list", "--porcelain"] => {
                    Some(format!("worktree {main}\nHEAD 1\nbranch refs/heads/main\n"))
                }
                ["status", ..] => Some(String::new()),
                _ => None,
            }
        }
    }

    #[test]
    fn root_repositories_follow_those_with_panes_without_repeating_them() {
        let dir = tempfile::tempdir().expect("dir");
        for repo in ["zeta/.git", "app/.git", "alpha/.git", "notes"] {
            fs::create_dir_all(dir.path().join(repo)).expect("mkdir");
        }
        let ctx = context().with_worktrees(WorktreeManager::new(Box::new(PerRepo)));
        let pane = ctx.insert_for_test(PaneSpec::default(), FakePane::shell());
        let place = PanePlace {
            worktree: Some("/src/app".into()),
            ..PanePlace::outside("/src/app")
        };
        ctx.lock().set_place(pane, Some(place));
        let root = dir.path().to_string_lossy().into_owned();
        let list = ctx.worktree_list(&[root.clone(), root]);
        let shown: Vec<_> = list
            .iter()
            .map(|e| (e.project.as_str(), e.panes.len(), e.status.is_some()))
            .collect();
        assert_eq!(
            shown,
            [("app", 1, true), ("alpha", 0, false), ("zeta", 0, false)],
            "app once, with its pane; a root named twice lists its repositories once"
        );
        assert!(list[1].main && list[1].branch.as_deref() == Some("main"));
    }
}
