//! One pane as the sidebar lists it.

use std::time::Duration;

use monarch_core::{AgentId, AgentState, PaneId};

use super::{GlyphLook, SubagentRow};

/// A pane under its project heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarRow {
    /// The pane a click focuses.
    pub pane: PaneId,
    /// Its tab number and name (`2 vim`).
    pub label: String,
    /// Its agent's state, drawn as a glyph before the label (`$` for a
    /// plain shell).
    pub state: AgentState,
    /// The agent it runs, whose icon follows the state glyph.
    pub agent: Option<AgentId>,
    /// How its glyph looks this frame (animated, coloured); `None` draws
    /// the state's plain glyph.
    pub look: Option<GlyphLook>,
    /// Its agent's activity, or where in the checkout it works (`src`),
    /// or its directory outside one; drawn dim after the label.
    pub detail: Option<String>,
    /// How long its agent has been in its state; drawn dim at the right
    /// (`3m`), taking room from the detail.
    pub age: Option<Duration>,
    /// How many prompts wait for its agent; drawn dim at the right
    /// (`+2`), before the age.
    pub queued: usize,
    /// It is the focused pane.
    pub focused: bool,
    /// It is in the shown tab; others are drawn dim.
    pub shown: bool,
    /// The sub-agents inside its agent, listed under it.
    pub subagents: Vec<SubagentRow>,
    /// When its sub-agents are folded, how many are hidden (those waiting
    /// on the user stay in `subagents`); a line says so.
    pub folded_subagents: Option<usize>,
}

impl SidebarRow {
    /// Folds its sub-agents to the ones waiting on the user or failed,
    /// counting the rest. Nothing to fold leaves it as it is.
    pub fn fold_subagents(&mut self) {
        if self.subagents.is_empty() {
            return;
        }
        let before = self.subagents.len();
        self.subagents
            .retain(|s| matches!(s.state, AgentState::Blocked | AgentState::Error));
        self.folded_subagents = Some(before - self.subagents.len());
    }

    /// Whether a folded project still lists it: it is focused, or its
    /// agent needs the user.
    #[must_use]
    pub fn stays_when_folded(&self) -> bool {
        self.focused || self.state.needs_attention()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_compare_by_content() {
        let row = SidebarRow {
            pane: PaneId(1),
            label: "1 zsh".into(),
            state: AgentState::Unknown,
            agent: None,
            look: None,
            detail: None,
            age: None,
            queued: 0,
            focused: true,
            shown: true,
            subagents: Vec::new(),
            folded_subagents: None,
        };
        let mut other = row.clone();
        assert_eq!(row, other);
        other.focused = false;
        assert_ne!(row, other);
        other.focused = true;
        other.age = Some(Duration::from_secs(3));
        assert_ne!(row, other);
        other.age = None;
        other.queued = 1;
        assert_ne!(row, other);
    }

    #[test]
    fn folding_sub_agents_keeps_those_waiting_on_you() {
        let child = |id: &str, state| SubagentRow {
            id: id.into(),
            label: "Explore".into(),
            state,
            look: None,
            detail: None,
        };
        let mut row = SidebarRow {
            pane: PaneId(1),
            label: "1 claude".into(),
            state: AgentState::Working,
            agent: None,
            look: None,
            detail: None,
            age: None,
            queued: 0,
            focused: false,
            shown: true,
            subagents: vec![
                child("a", AgentState::Working),
                child("b", AgentState::Blocked),
                child("c", AgentState::Done),
            ],
            folded_subagents: None,
        };
        assert!(!row.stays_when_folded(), "working, not focused");
        row.fold_subagents();
        assert_eq!(row.folded_subagents, Some(2));
        assert_eq!(row.subagents.len(), 1);
        assert_eq!(row.subagents[0].id, "b");
        let mut none = SidebarRow {
            subagents: Vec::new(),
            folded_subagents: None,
            ..row.clone()
        };
        none.fold_subagents();
        assert_eq!(none.folded_subagents, None, "nothing to fold");
        row.state = AgentState::Done;
        assert!(row.stays_when_folded(), "done: still asking for you");
    }
}
