//! What a fold in the sidebar folds: a project's panes or a pane's
//! sub-agents.

use monarch_core::PaneId;

/// Something the sidebar can fold away, keyed so the fold outlives the
/// rows it hides being rebuilt every frame.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SidebarFold {
    /// A project's panes, by its checkout's top directory (`None` for the
    /// panes outside any repository, under `Scratch`).
    Project(Option<String>),
    /// The sub-agents listed under a pane.
    Subagents(PaneId),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_are_told_apart_by_what_they_fold() {
        let repo = SidebarFold::Project(Some("/w/monarch".into()));
        assert_eq!(repo, SidebarFold::Project(Some("/w/monarch".into())));
        assert_ne!(repo, SidebarFold::Project(None), "Scratch is its own");
        assert_ne!(
            SidebarFold::Subagents(PaneId(1)),
            SidebarFold::Subagents(PaneId(2))
        );
    }
}
