//! Which fold a click on a sidebar line toggles.

use ratatui::layout::Rect;

use super::{Line, Sidebar};
use crate::SidebarFold;

impl Sidebar<'_> {
    /// The fold host row `y` of `area` toggles: a project's heading folds
    /// the project, a folded sub-agent line its pane's sub-agents. `None`
    /// for pane rows (a click focuses them) and blank lines.
    #[must_use]
    pub fn fold_at(&self, area: Rect, y: u16) -> Option<SidebarFold> {
        let (_, line) = self.lines(area).find(|(at, _)| *at == y)?;
        match line {
            Line::Heading(group) => Some(SidebarFold::Project(group.worktree.clone())),
            Line::Folded(row, _) => Some(SidebarFold::Subagents(row.pane)),
            Line::Pane(_) | Line::Subagent(..) | Line::Gap => None,
        }
    }
}
