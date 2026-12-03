//! A heading in the sidebar: one git checkout, or the panes outside any.

use monarch_proto::CheckoutStatus;

use super::SidebarRow;

/// Panes working in one checkout (`monarch  main`), or in no repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarGroup {
    /// The checkout's top directory; `None` for panes outside a repository.
    pub worktree: Option<String>,
    /// The heading: the project's name, or `Scratch`.
    pub title: String,
    /// The branch, drawn dim beside the title.
    pub detail: Option<String>,
    /// Uncommitted files and unpushed commits, drawn at the right.
    pub status: Option<CheckoutStatus>,
    /// Its panes in tab order.
    pub rows: Vec<SidebarRow>,
    /// When it is folded, how many rows are hidden (the focused pane and
    /// agents that need the user stay in `rows`).
    pub folded: Option<usize>,
}

impl SidebarGroup {
    /// Heading for panes outside any repository.
    pub const SCRATCH: &'static str = "Scratch";

    /// The group for panes outside any repository.
    #[must_use]
    pub fn scratch() -> Self {
        Self {
            worktree: None,
            title: Self::SCRATCH.into(),
            detail: None,
            status: None,
            rows: Vec::new(),
            folded: None,
        }
    }

    /// Folds it to the rows that stay when folded, counting the rest.
    pub fn fold(&mut self) {
        let before = self.rows.len();
        self.rows.retain(SidebarRow::stays_when_folded);
        self.folded = Some(before - self.rows.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_has_no_checkout_and_starts_empty() {
        let group = SidebarGroup::scratch();
        assert_eq!(group.title, "Scratch");
        assert!(group.worktree.is_none() && group.rows.is_empty());
        assert_eq!(group.folded, None);
    }

    #[test]
    fn folding_keeps_the_focused_pane_and_agents_that_need_you() {
        use monarch_core::{AgentState, PaneId};
        let row = |pane: u32, state, focused| SidebarRow {
            pane: PaneId(pane),
            label: String::new(),
            state,
            agent: None,
            look: None,
            detail: None,
            age: None,
            queued: 0,
            focused,
            shown: true,
            subagents: Vec::new(),
            folded_subagents: None,
        };
        let mut group = SidebarGroup::scratch();
        group.rows = vec![
            row(1, AgentState::Working, false),
            row(2, AgentState::Blocked, false),
            row(3, AgentState::Unknown, true),
            row(4, AgentState::Idle, false),
        ];
        group.fold();
        let kept: Vec<u32> = group.rows.iter().map(|r| r.pane.0).collect();
        assert_eq!(kept, [2, 3]);
        assert_eq!(group.folded, Some(2));
    }
}
