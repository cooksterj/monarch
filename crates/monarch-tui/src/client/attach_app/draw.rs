//! Drawing one frame: host modes and title, then panes, status line and
//! the pop-ups inside a synchronized update.

use std::io::Write;
use std::time::Instant;

use monarch_core::Action;
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::crossterm::{execute, queue};
use ratatui::layout::Rect;

use super::AttachApp;
use super::popups::Popups;
use crate::client::{AttachOptions, AttachView, WindowTitle};
use crate::{
    Chrome, FileViewerView, MouseOwner, PopupViews, ReviewView, Sidebar, SidebarGroup, StatusLine,
    TuiError, WhichKey,
};

/// The smallest pane the viewer opens over; in a smaller one it covers
/// every pane, as one pane is too narrow to read code in.
const VIEWER_MIN_COLS: u16 = 30;
const VIEWER_MIN_ROWS: u16 = 8;

impl AttachApp {
    /// Mirrors the focused pane onto the host, then draws every visible
    /// pane, inside one synchronized update when the host supports it.
    pub(super) fn draw(&mut self) -> Result<(), TuiError> {
        if let Some(deadline) = self.first_frame {
            // The host still shows the session switched from (or nothing
            // yet): keep it until this one's panes can be drawn.
            if !self.state.complete() && Instant::now() < deadline {
                return Ok(());
            }
            self.first_frame = None;
        }
        let focus = self.state.focus();
        if let Some(screen) = focus.and_then(|p| self.state.screen(p)) {
            self.mirror
                .sync(&screen.modes, &screen.cursor, &mut self.out);
        }
        let title = WindowTitle::format(
            &self.opts.window_title,
            &self.opts.session,
            focus,
            self.state.focused_title(),
        );
        self.mirror.sync_title(Some(&title), &mut self.out);
        let io = |e| TuiError::io("drawing", e);
        if self.host.sync_output {
            queue!(self.ui.backend_mut(), BeginSynchronizedUpdate).map_err(io)?;
        }
        self.ui.backend_mut().write_all(&self.out).map_err(io)?;
        self.out.clear();
        self.size_review();
        self.size_help();
        self.size_info();
        self.paint()?;
        if self.host.sync_output {
            execute!(self.ui.backend_mut(), EndSynchronizedUpdate).map_err(io)?;
        }
        self.dirty = false;
        self.last_draw = Instant::now();
        Ok(())
    }

    /// Draws panes, the status line and the key popup.
    fn paint(&mut self) -> Result<(), TuiError> {
        let groups = self.sidebar_rows();
        self.follow_focus(&groups);
        let (tabs, active_tab) = self.status_tabs();
        let copy = self.copy_view();
        let notice = self.notice.as_ref().map(|(text, _)| text.as_str());
        let chrome = Chrome::new(self.glyphs.theme());
        let mut popups = popup_views(&self.popups, &self.opts, chrome);
        popups.viewer_area = self.viewer_area();
        let view = AttachView {
            state: &self.state,
            status: StatusLine {
                tabs: &tabs,
                active_tab,
                attention: &self.attention_badge(),
                pending: self.prefix_pending,
                message: notice.or(copy.as_ref().map(|c| c.status.as_str())),
                mouse: MouseOwner::new(self.mirror.captures_mouse()),
                chrome,
                ..session_status(&self.opts)
            },
            sidebar: Some(Sidebar {
                chrome,
                ..self.sidebar_widget(&groups)
            }),
            selection: copy
                .as_ref()
                .map_or_else(|| self.selection_span(), |c| c.selection),
            matches: copy.as_ref().map_or(&[][..], |c| &c.matches),
            copy_cursor: copy.as_ref().and_then(|c| c.cursor),
            popups,
            which_key: (self.popup && !self.any_overlay()).then_some(WhichKey {
                entries: &self.which_key,
                title: &self.opts.prefix_label,
                chrome,
            }),
        };
        self.ui
            .draw(|frame| view.draw(frame))
            .map(drop)
            .map_err(|e| TuiError::io("drawing", e))
    }

    /// Tells the review pane and the file viewer how many lines a page
    /// holds.
    fn size_review(&mut self) {
        let rows = AttachView::pane_area(self.size, self.state.left()).rows;
        if let Some(review) = self.popups.review.as_mut() {
            review.set_page(ReviewView::diff_rows(rows));
        }
        let viewer_rows = self.viewer_area().map_or(rows, |area| area.height);
        if let Some(viewer) = self.popups.viewer.as_mut() {
            viewer.set_page(FileViewerView::code_rows(viewer_rows));
        }
    }

    /// The pane the viewer was opened from, when it is big enough to read
    /// code in; else `None`, and the viewer covers every pane.
    fn viewer_area(&self) -> Option<Rect> {
        let pane = self.popups.viewer.as_ref()?.pane();
        let rects = self.state.pane_rects();
        let (_, r) = rects.into_iter().find(|(id, _)| *id == pane)?;
        (r.cols >= VIEWER_MIN_COLS && r.rows >= VIEWER_MIN_ROWS)
            .then(|| Rect::new(r.x, r.y, r.cols, r.rows))
    }

    /// The sidebar's groups with animated glyphs; none while it is hidden.
    fn sidebar_rows(&mut self) -> Vec<SidebarGroup> {
        let mut groups = if self.state.left() > 0 {
            self.state.sidebar_groups(Self::now())
        } else {
            Vec::new()
        };
        self.dress(&mut groups);
        groups
    }
}

/// The status line's session, prefix and detach key, with nothing else
/// shown yet.
fn session_status(opts: &AttachOptions) -> StatusLine<'_> {
    StatusLine {
        session: &opts.session,
        tabs: &[],
        active_tab: 0,
        attention: &[],
        prefix: &opts.prefix_label,
        detach: opts.keymap.key_for(Action::Detach),
        pending: false,
        message: None,
        mouse: MouseOwner::new(false),
        chrome: Chrome::default(),
    }
}

/// The open pop-ups as widgets, aged against the clock now.
fn popup_views<'a>(
    popups: &'a Popups,
    opts: &'a AttachOptions,
    chrome: Chrome<'a>,
) -> PopupViews<'a> {
    let now = AttachApp::now();
    popups.views(chrome, &opts.prefix_label, opts.animations, now)
}
