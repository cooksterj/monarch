//! Paths under the home directory written as `~/…`.

use std::path::{Path, PathBuf};

/// The home directory that reports abbreviate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HomePath(Option<PathBuf>);

impl HomePath {
    /// Abbreviates paths under `home`; none when `home` is empty or `/`.
    pub fn new(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        let useful = !home.as_os_str().is_empty() && home != Path::new("/");
        Self(useful.then_some(home))
    }

    /// `HOME`, from the environment.
    pub fn from_env() -> Self {
        Self::new(std::env::var_os("HOME").unwrap_or_default())
    }

    /// `text` with every path under home written `~/…`.
    pub fn shorten(&self, text: &str) -> String {
        let Some(home) = self.0.as_ref().and_then(|h| h.to_str()) else {
            return text.to_owned();
        };
        let home = home.trim_end_matches('/');
        text.replace(&format!("{home}/"), "~/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_under_home_start_with_a_tilde() {
        let home = HomePath::new("/Users/jo");
        assert_eq!(
            home.shorten("13 hooks missing in /Users/jo/.claude/settings.json"),
            "13 hooks missing in ~/.claude/settings.json"
        );
        assert_eq!(
            home.shorten("/Users/joanna/x"),
            "/Users/joanna/x",
            "only whole names"
        );
        assert_eq!(HomePath::new("/").shorten("/etc/x"), "/etc/x");
        assert_eq!(HomePath::new("").shorten("/a/b"), "/a/b");
    }
}
