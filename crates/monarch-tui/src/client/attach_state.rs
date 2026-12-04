//! The client's model of the session, built only from server messages.

use std::collections::{BTreeMap, BTreeSet};

use monarch_core::{PaneId, Rect};
use monarch_proto::{
    AgentStatus, AgentTiming, Delta, LayoutMsg, ModeFlags, PaneLayout, PanePlace, PaneSummary,
    Screen, ServerMsg, StyleCache, TabSummary,
};

use super::{Applied, FocusView, PaneReplica};

mod ages;
mod attention;
mod facts;
mod sidebar;

/// Longest pane title shown in a tab label, in characters.
const TAB_TITLE: usize = 20;

/// Layout, decoded pane screens, titles and the connection's style cache.
/// Pure data: applying a message never does I/O, it reports what to do in
/// an [`Applied`].
#[derive(Debug, Clone, Default)]
pub struct AttachState {
    styles: StyleCache,
    layout: Option<LayoutMsg>,
    panes: BTreeMap<PaneId, PaneReplica>,
    titles: BTreeMap<PaneId, String>,
    commands: BTreeMap<PaneId, String>,
    places: BTreeMap<PaneId, Option<PanePlace>>,
    agents: BTreeMap<PaneId, AgentStatus>,
    /// The clock facts behind each pane's agent age, from the latest
    /// `Agent`.
    timing: BTreeMap<PaneId, Option<AgentTiming>>,
    resyncing: BTreeSet<PaneId>,
    /// Columns left of the panes (the sidebar); layout coordinates are
    /// shifted right by this on the host.
    left: u16,
    /// What the user folded in the sidebar.
    folds: crate::SidebarFolds,
}

impl AttachState {
    /// An empty model (nothing received yet).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies one server message.
    pub fn apply(&mut self, msg: ServerMsg, out: &mut Applied) {
        match msg {
            ServerMsg::Layout(layout) => {
                self.panes
                    .retain(|id, _| layout.panes.iter().any(|p| p.pane == *id));
                self.layout = Some(layout);
                out.redraw = true;
            }
            ServerMsg::Snapshot(snapshot) => {
                self.resyncing.remove(&snapshot.pane);
                let replica = PaneReplica::from_snapshot(&snapshot, &self.styles);
                self.panes.insert(snapshot.pane, replica);
                out.redraw = true;
            }
            ServerMsg::Delta(delta) => self.apply_delta(&delta, out),
            ServerMsg::DefineStyle(def) => self.styles.define(def),
            ServerMsg::ResetStyles => self.styles.clear(),
            msg @ (ServerMsg::Title { .. }
            | ServerMsg::Command { .. }
            | ServerMsg::Place { .. }
            | ServerMsg::Agent { .. }) => {
                self.apply_fact(msg, out);
                out.redraw = true;
            }
            ServerMsg::PaneExited { pane } => {
                self.panes.remove(&pane);
                out.exited.push(pane);
                out.redraw = true;
            }
            msg => out.collect(msg),
        }
    }

    /// Applies a delta, or asks for a snapshot when it does not fit.
    fn apply_delta(&mut self, delta: &Delta, out: &mut Applied) {
        match self.panes.get_mut(&delta.pane) {
            Some(replica) if replica.accepts(delta) => {
                replica.apply(delta, &self.styles);
                out.redraw = true;
            }
            _ if self.resyncing.insert(delta.pane) => out.resync.push(delta.pane),
            _ => {}
        }
    }

    /// Moves the panes right of a `left`-column sidebar.
    pub fn set_left(&mut self, left: u16) {
        self.left = left;
    }

    /// Columns left of the panes.
    #[must_use]
    pub fn left(&self) -> u16 {
        self.left
    }

    /// The current layout, once received.
    #[must_use]
    pub fn layout(&self) -> Option<&LayoutMsg> {
        self.layout.as_ref()
    }

    /// The focused pane.
    #[must_use]
    pub fn focus(&self) -> Option<PaneId> {
        self.layout.as_ref()?.focus
    }

    /// A pane's decoded screen.
    #[must_use]
    pub fn screen(&self, pane: PaneId) -> Option<&Screen> {
        self.panes.get(&pane).map(|r| &r.screen)
    }

    /// Whether there is a layout and a screen for every pane in it, so a
    /// frame drawn now shows no pane blank for want of its snapshot.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.layout
            .as_ref()
            .is_some_and(|l| l.panes.iter().all(|p| self.panes.contains_key(&p.pane)))
    }

    /// The focused pane's title, preferring the latest `Title` message.
    #[must_use]
    pub fn focused_title(&self) -> Option<&str> {
        let focus = self.focus()?;
        let title = match self.titles.get(&focus) {
            Some(title) => title.as_str(),
            None => self.layout.as_ref()?.focused()?.title.as_deref()?,
        };
        Some(PaneSummary::clean_title(title))
    }

    /// One label per tab (`1 vim`, `2 ✻ api`, `3 zsh [Z]`: an agent's icon
    /// before its name) and the shown tab's index,
    /// named after each tab's focused pane (see [`Self::all_panes`]).
    #[must_use]
    pub fn tab_labels(&self) -> (Vec<String>, usize) {
        let Some(layout) = self.layout.as_ref() else {
            return (Vec::new(), 0);
        };
        let labels = layout
            .tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                let name = shorten(self.tab_name(tab).trim());
                let icon = tab.focused().and_then(|p| self.agent(p).agent.as_ref());
                let mut label = match icon {
                    Some(agent) => format!("{} {} {name}", i + 1, agent.icon()),
                    None => format!("{} {name}", i + 1),
                };
                if tab.zoomed {
                    label.push_str(" [Z]");
                }
                label.trim_end().to_owned()
            })
            .collect();
        (labels, layout.active_tab)
    }

    /// Every pane in every tab, in tab then reading order, as
    /// `(tab index, pane, name)`. A pane is named by its title, or by its
    /// foreground program when the title is blank, following the latest
    /// `Title` and `Command` messages.
    #[must_use]
    pub fn all_panes(&self) -> Vec<(usize, PaneId, &str)> {
        let Some(layout) = self.layout.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (i, tab) in layout.tabs.iter().enumerate() {
            for pane in &tab.panes {
                out.push((i, pane.pane, self.name(tab, pane)));
            }
        }
        out
    }

    /// The shown tab, if a layout has arrived.
    #[must_use]
    pub fn shown_tab(&self) -> Option<&TabSummary> {
        let layout = self.layout.as_ref()?;
        layout.tabs.get(layout.active_tab)
    }

    /// What `tab` is called: the name the user gave it, else its focused
    /// pane's (given or automatic).
    #[must_use]
    pub fn tab_name<'a>(&'a self, tab: &'a TabSummary) -> &'a str {
        let focused = || tab.focused().map_or("", |p| self.own_name(p));
        tab.name.as_deref().unwrap_or_else(focused)
    }

    /// What a pane in `tab` is called in rows and lists: the name the user
    /// gave the pane; else the tab's, when the pane is alone in it; else
    /// its title or program. So the panes of a split named tab keep apart
    /// until each is named.
    #[must_use]
    pub fn name<'a>(&'a self, tab: &'a TabSummary, sent: &'a PaneSummary) -> &'a str {
        let alone = tab.panes.len() == 1;
        match (sent.given_name.as_deref(), tab.name.as_deref()) {
            (Some(given), _) => given,
            (None, Some(tab_name)) if alone => tab_name,
            (None, _) => self.pane_name(sent),
        }
    }

    /// A pane's own name: the one given it, else its title or program.
    fn own_name<'a>(&'a self, sent: &'a PaneSummary) -> &'a str {
        sent.given_name
            .as_deref()
            .unwrap_or_else(|| self.pane_name(sent))
    }

    /// A pane's name from what the layout said and later messages.
    fn pane_name<'a>(&'a self, sent: &'a PaneSummary) -> &'a str {
        if let Some(kind) = &self.agent(sent).agent {
            return kind.as_str();
        }
        let latest = |map: &'a BTreeMap<PaneId, String>| map.get(&sent.pane).map(String::as_str);
        let title = latest(&self.titles).or(sent.title.as_deref());
        let command = latest(&self.commands).or(sent.command.as_deref());
        PaneSummary::pick(title, command).unwrap_or_default()
    }

    /// Every visible pane and its place on the host.
    #[must_use]
    pub fn pane_rects(&self) -> Vec<(PaneId, Rect)> {
        self.layout.as_ref().map_or_else(Vec::new, |layout| {
            layout
                .panes
                .iter()
                .map(|p| {
                    (
                        p.pane,
                        Rect::new(p.x + self.left, p.y, p.size.cols, p.size.rows),
                    )
                })
                .collect()
        })
    }

    /// The focused pane as the input thread needs it.
    #[must_use]
    pub fn focus_view(&self) -> FocusView {
        let focused = self.layout.as_ref().and_then(LayoutMsg::focused);
        focused.map_or_else(FocusView::default, |pane| self.view_of(pane))
    }

    /// Every visible pane as the input thread needs it, so the wheel
    /// reaches the pane under the pointer.
    #[must_use]
    pub fn pane_views(&self) -> Vec<FocusView> {
        let panes = self.layout.as_ref().map_or(&[][..], |l| &l.panes);
        panes.iter().map(|pane| self.view_of(pane)).collect()
    }

    fn view_of(&self, pane: &PaneLayout) -> FocusView {
        let screen = self.screen(pane.pane);
        FocusView {
            pane: Some(pane.pane),
            x: pane.x + self.left,
            y: pane.y,
            cols: pane.size.cols,
            rows: pane.size.rows,
            modes: screen.map_or(ModeFlags::empty(), |s| s.modes.flags),
            scrolled: screen.is_some_and(|s| s.display_offset > 0),
        }
    }
}

/// `title`, cut to [`TAB_TITLE`] characters with an ellipsis.
fn shorten(title: &str) -> String {
    if title.chars().count() <= TAB_TITLE {
        return title.to_owned();
    }
    let mut short: String = title.chars().take(TAB_TITLE - 1).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests;
