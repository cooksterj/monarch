//! A file Monarch owns outright in an agent's config (its skill, its
//! OpenCode plugin): putting this version's copy in, or taking it out,
//! backing up a copy the user changed.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;

use super::{ChangeKind, ConfigFile, config_file::sibling};

/// The skill as this version of Monarch ships it.
pub(crate) const SKILL: &str = include_str!("../../skills/monarch/SKILL.md");

/// One file Monarch owns, as it was read, and what this version puts
/// there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnedFile {
    file: ConfigFile,
    content: String,
    /// Whether its directory is Monarch's too, removed with it when empty.
    own_dir: bool,
}

impl OwnedFile {
    /// Monarch's skill under an agent's `skills` directory
    /// (`<skills>/monarch/SKILL.md`); it need not exist.
    pub fn skill(skills: &Path) -> anyhow::Result<Self> {
        let file = ConfigFile::read(&skills.join("monarch").join("SKILL.md"))?;
        Ok(Self {
            file,
            content: SKILL.to_owned(),
            own_dir: true,
        })
    }

    /// The file at `path`, which should hold `content`; it need not exist.
    pub fn read(path: &Path, content: String) -> anyhow::Result<Self> {
        let file = ConfigFile::read(path)?;
        Ok(Self {
            file,
            content,
            own_dir: false,
        })
    }

    /// Where it lives.
    pub fn path(&self) -> &Path {
        &self.file.path
    }

    /// What installing (or, with `uninstall`, removing) it would do.
    pub fn plan(&self, uninstall: bool) -> ChangeKind {
        match (self.file.text.as_deref(), uninstall) {
            (None, false) => ChangeKind::Added,
            (Some(text), false) if text == self.content => ChangeKind::Unchanged,
            (Some(_), false) => ChangeKind::Updated,
            (Some(_), true) => ChangeKind::Removed,
            (None, true) => ChangeKind::Unchanged,
        }
    }

    /// Does what [`plan`](Self::plan) said. A copy that differs from this
    /// version's is backed up first; returns the backup's path.
    pub fn apply(&self, kind: ChangeKind, stamp: u64) -> anyhow::Result<Option<PathBuf>> {
        let path = self.path();
        let dir = path.parent().unwrap_or(path);
        match kind {
            ChangeKind::Added | ChangeKind::Updated => {
                fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
                self.file.replace(&self.content, stamp)
            }
            ChangeKind::Removed => self.remove(dir, stamp),
            ChangeKind::Skipped | ChangeKind::Unchanged => Ok(None),
        }
    }

    /// Deletes it, keeping a copy if the user changed it, and its
    /// directory if that is Monarch's and nothing else is in it.
    fn remove(&self, dir: &Path, stamp: u64) -> anyhow::Result<Option<PathBuf>> {
        let path = self.path();
        let backup = if self.file.text.as_deref() == Some(self.content.as_str()) {
            None
        } else {
            let backup = sibling(path, &format!("monarch-backup-{stamp}"));
            fs::copy(path, &backup).with_context(|| format!("backing up {}", path.display()))?;
            Some(backup)
        };
        fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
        if self.own_dir {
            let _ = fs::remove_dir(dir);
        }
        Ok(backup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill_at(skills: &Path) -> OwnedFile {
        OwnedFile::skill(skills).expect("read")
    }

    #[test]
    fn a_file_in_a_shared_directory_leaves_the_directory() {
        let home = tempfile::tempdir().expect("dir");
        let path = home.path().join("plugins/monarch.js");
        let plugin = OwnedFile::read(&path, "v1".into()).expect("read");
        assert_eq!(plugin.plan(false), ChangeKind::Added);
        plugin.apply(ChangeKind::Added, 1).expect("added");
        let newer = OwnedFile::read(&path, "v2".into()).expect("read");
        assert_eq!(newer.plan(false), ChangeKind::Updated, "a new version");
        newer.apply(ChangeKind::Removed, 2).expect("removed");
        assert!(!path.exists());
        assert!(
            home.path().join("plugins").is_dir(),
            "not Monarch's to remove"
        );
    }

    #[test]
    fn installs_once_then_removes_cleanly() {
        let home = tempfile::tempdir().expect("dir");
        let skills = home.path().join("skills");
        let skill = skill_at(&skills);
        assert_eq!(skill.plan(true), ChangeKind::Unchanged, "nothing to remove");
        assert_eq!(skill.plan(false), ChangeKind::Added);
        assert_eq!(skill.apply(ChangeKind::Added, 1).expect("added"), None);
        let path = skills.join("monarch/SKILL.md");
        assert_eq!(fs::read_to_string(&path).expect("written"), SKILL);
        let skill = skill_at(&skills);
        assert_eq!(skill.plan(false), ChangeKind::Unchanged);
        assert_eq!(skill.apply(ChangeKind::Removed, 2).expect("removed"), None);
        assert!(!skills.join("monarch").exists(), "its directory goes too");
    }

    #[test]
    fn a_changed_copy_is_backed_up_before_it_is_replaced_or_removed() {
        let home = tempfile::tempdir().expect("dir");
        let dir = home.path().join("monarch");
        fs::create_dir_all(&dir).expect("dir");
        fs::write(dir.join("SKILL.md"), "my notes").expect("write");
        let skill = skill_at(home.path());
        assert_eq!(skill.plan(false), ChangeKind::Updated);
        let backup = skill.apply(ChangeKind::Updated, 3).expect("updated");
        assert_eq!(backup, Some(dir.join("SKILL.md.monarch-backup-3")));
        fs::write(dir.join("SKILL.md"), "edited again").expect("write");
        let skill = skill_at(home.path());
        let backup = skill.apply(ChangeKind::Removed, 4).expect("removed");
        let backup = backup.expect("kept");
        assert_eq!(fs::read_to_string(backup).expect("backup"), "edited again");
        assert!(!dir.join("SKILL.md").exists());
        assert!(dir.exists(), "the backups stay");
    }
}
