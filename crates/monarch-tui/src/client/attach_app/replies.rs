//! The server's answers to this client's own requests (reviews,
//! worktrees, explanations, quotes, files) and files sent to view, each handed to the pop-up
//! that asked.

use super::AttachApp;
use crate::{Applied, Quote};

impl AttachApp {
    /// Hands each answer in `applied` to whatever asked for it.
    pub(super) fn after_replies(&mut self, applied: &mut Applied) {
        if let Some(ids) = applied.installed.take() {
            self.opts.agents = self.opts.agents.clone().with_installed(ids);
            monarch_core::AgentRegistry::set_current(self.opts.agents.clone());
        }
        for (pane, review) in std::mem::take(&mut applied.reviews) {
            self.loaded_review(pane, review);
        }
        for made in std::mem::take(&mut applied.worktrees) {
            self.worktree_made(made);
        }
        for list in std::mem::take(&mut applied.worktree_lists) {
            self.loaded_worktrees(list);
        }
        for removed in std::mem::take(&mut applied.removed) {
            self.worktree_removed(removed);
        }
        for (pane, explained) in std::mem::take(&mut applied.explained) {
            self.explained(pane, explained);
        }
        for (pane, text, source) in std::mem::take(&mut applied.quotes) {
            self.quoted(Quote::selected(pane, text, source));
        }
        for (pane, files) in std::mem::take(&mut applied.files) {
            self.listed_files(pane, files);
        }
        for (pane, file) in std::mem::take(&mut applied.opened) {
            self.opened_file(pane, file);
        }
        for (pane, file, line) in std::mem::take(&mut applied.viewed) {
            self.view_file(pane, file, line);
        }
        for (pane, text) in std::mem::take(&mut applied.not_files) {
            self.not_a_file(pane, text);
        }
    }
}
