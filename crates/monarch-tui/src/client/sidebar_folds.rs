//! Which parts of the sidebar the user folded away. Client-side only:
//! each attached client folds its own sidebar.

use std::collections::BTreeSet;

use crate::SidebarFold;

/// The folds in effect. Pure data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SidebarFolds {
    folded: BTreeSet<SidebarFold>,
}

impl SidebarFolds {
    /// Folds `fold` if it is open, else opens it.
    pub fn toggle(&mut self, fold: SidebarFold) {
        if !self.folded.remove(&fold) {
            self.folded.insert(fold);
        }
    }

    /// Whether `fold` is folded.
    #[must_use]
    pub fn is_folded(&self, fold: &SidebarFold) -> bool {
        self.folded.contains(fold)
    }
}

#[cfg(test)]
mod tests {
    use monarch_core::PaneId;

    use super::*;

    #[test]
    fn toggling_folds_then_unfolds() {
        let mut folds = SidebarFolds::default();
        let scratch = SidebarFold::Project(None);
        assert!(!folds.is_folded(&scratch), "everything starts open");
        folds.toggle(scratch.clone());
        assert!(folds.is_folded(&scratch));
        assert!(!folds.is_folded(&SidebarFold::Subagents(PaneId(1))));
        folds.toggle(scratch.clone());
        assert!(!folds.is_folded(&scratch));
    }
}
