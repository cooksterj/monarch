//! The focused pane, shared with the input thread.

use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use monarch_core::{PaneId, Rect};
use monarch_proto::ModeFlags;

use super::{DividerGrab, FocusView};

/// Lock-free hand-off from the main loop (which decodes frames) to the input
/// thread (which must know where keys go and how to filter them).
#[derive(Debug, Default)]
pub struct SharedFocus {
    pane: AtomicU32,
    modes: AtomicU32,
    rect: AtomicU64,
    scrolled: AtomicBool,
    /// A pop-up (palette, picker) is open and takes the keys.
    overlay: AtomicBool,
    /// The pane the pop-up belongs to, when it claims the keys only while
    /// that pane is focused (the file viewer); 0 for none.
    pinned: AtomicU32,
    /// Every visible pane's place, read only on mouse presses.
    panes: Mutex<Vec<(PaneId, Rect)>>,
    /// Every visible pane's place and modes, read only on the wheel.
    views: Mutex<Vec<FocusView>>,
    /// Host columns the sidebar takes at the left; 0 when hidden.
    sidebar: AtomicU16,
}

impl SharedFocus {
    /// Publishes the focused pane. The pane id is stored last, so a reader
    /// that sees it also sees the rest.
    pub fn set(&self, view: &FocusView) {
        let rect = [view.x, view.y, view.cols, view.rows]
            .iter()
            .fold(0u64, |acc, v| (acc << 16) | u64::from(*v));
        self.rect.store(rect, Ordering::Release);
        self.modes.store(view.modes.bits(), Ordering::Release);
        self.scrolled.store(view.scrolled, Ordering::Release);
        self.pane
            .store(view.pane.map_or(0, |p| p.0), Ordering::Release);
    }

    /// The focused pane, if any.
    #[must_use]
    pub fn pane(&self) -> Option<PaneId> {
        match self.pane.load(Ordering::Acquire) {
            0 => None,
            id => Some(PaneId(id)),
        }
    }

    /// The focused pane, waiting up to `timeout` for the first layout so
    /// keys typed right after attaching are not lost. Polls only while no
    /// pane is known, which is only at startup.
    #[must_use]
    pub fn wait_pane(&self, timeout: Duration) -> Option<PaneId> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(pane) = self.pane() {
                return Some(pane);
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The focused pane's modes.
    #[must_use]
    pub fn modes(&self) -> ModeFlags {
        ModeFlags::from_bits_truncate(self.modes.load(Ordering::Acquire))
    }

    /// Whether the focused pane shows scrollback.
    #[must_use]
    pub fn scrolled(&self) -> bool {
        self.scrolled.load(Ordering::Acquire)
    }

    /// Notes that a scroll-to-bottom was requested, so later keys do not
    /// request it again before the next frame arrives.
    pub fn clear_scrolled(&self) {
        self.scrolled.store(false, Ordering::Release);
    }

    /// Whether a pop-up has the keys, so they go to the main loop instead
    /// of the pane: one is open and, if it is pinned to a pane, that pane
    /// is focused.
    #[must_use]
    pub fn overlay(&self) -> bool {
        self.overlay.load(Ordering::Acquire)
            && self.pinned().is_none_or(|pane| self.pane() == Some(pane))
    }

    /// Pins the pop-up's claim on the keys to `pane` (`None`: wherever the
    /// focus is).
    pub fn pin_overlay(&self, pane: Option<PaneId>) {
        self.pinned
            .store(pane.map_or(0, |p| p.0), Ordering::Release);
    }

    /// The pane the pop-up's claim is pinned to.
    #[must_use]
    pub fn pinned(&self) -> Option<PaneId> {
        match self.pinned.load(Ordering::Acquire) {
            0 => None,
            id => Some(PaneId(id)),
        }
    }

    /// Opens or closes the pop-up's claim on the keys.
    pub fn set_overlay(&self, open: bool) {
        self.overlay.store(open, Ordering::Release);
    }

    /// Publishes where every visible pane is, for clicks.
    pub fn set_panes(&self, panes: Vec<(PaneId, Rect)>) {
        *self.lock_panes() = panes;
    }

    /// Publishes how many columns the sidebar takes.
    pub fn set_sidebar(&self, cols: u16) {
        self.sidebar.store(cols, Ordering::Release);
    }

    /// Whether host column `col` is in the sidebar.
    #[must_use]
    pub fn in_sidebar(&self, col: u16) -> bool {
        col < self.sidebar.load(Ordering::Acquire)
    }

    /// The divider under host cell (`col`, `row`), if a press there
    /// should start a resize.
    #[must_use]
    pub fn divider_at(&self, col: u16, row: u16) -> Option<DividerGrab> {
        let left = self.sidebar.load(Ordering::Acquire);
        DividerGrab::at(&self.lock_panes(), left, col, row)
    }

    /// Columns the sidebar takes.
    #[must_use]
    pub fn sidebar(&self) -> u16 {
        self.sidebar.load(Ordering::Acquire)
    }

    /// The pane under host cell (`col`, `row`).
    #[must_use]
    pub fn pane_at(&self, col: u16, row: u16) -> Option<PaneId> {
        self.lock_panes()
            .iter()
            .find(|(_, r)| r.contains(col, row))
            .map(|(p, _)| *p)
    }

    /// Publishes every visible pane's place and modes, for the wheel.
    pub fn set_views(&self, views: Vec<FocusView>) {
        *self.views.lock().unwrap_or_else(PoisonError::into_inner) = views;
    }

    /// The visible pane under host cell (`col`, `row`), as the wheel needs
    /// it.
    #[must_use]
    pub fn view_at(&self, col: u16, row: u16) -> Option<FocusView> {
        let views = self.views.lock().unwrap_or_else(PoisonError::into_inner);
        views.iter().find(|v| v.local(col, row).is_some()).copied()
    }

    fn lock_panes(&self) -> std::sync::MutexGuard<'_, Vec<(PaneId, Rect)>> {
        self.panes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Everything at once.
    #[must_use]
    pub fn view(&self) -> FocusView {
        let pane = self.pane();
        let rect = self.rect.load(Ordering::Acquire);
        let part = |shift: u32| (rect >> shift) as u16;
        FocusView {
            pane,
            x: part(48),
            y: part(32),
            cols: part(16),
            rows: part(0),
            modes: self.modes(),
            scrolled: self.scrolled(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_empty_and_round_trips() {
        let focus = SharedFocus::default();
        assert_eq!(focus.view(), FocusView::default());
        let view = FocusView {
            pane: Some(PaneId(3)),
            x: 1,
            y: 2,
            cols: 300,
            rows: 65535,
            modes: ModeFlags::BRACKETED_PASTE,
            scrolled: true,
        };
        focus.set(&view);
        assert_eq!(focus.view(), view);
        assert_eq!(focus.pane(), Some(PaneId(3)));
        focus.clear_scrolled();
        assert!(!focus.scrolled());
        assert!(!focus.overlay());
        focus.set_overlay(true);
        assert!(focus.overlay());
    }

    #[test]
    fn a_pinned_overlay_has_the_keys_only_on_its_pane() {
        let focus = SharedFocus::default();
        let on = |pane| {
            focus.set(&FocusView {
                pane: Some(PaneId(pane)),
                ..FocusView::default()
            });
        };
        focus.set_overlay(true);
        focus.pin_overlay(Some(PaneId(1)));
        on(1);
        assert!(focus.overlay(), "the viewer's pane");
        on(2);
        assert!(!focus.overlay(), "keys go to the other pane");
        focus.pin_overlay(None);
        assert!(focus.overlay(), "unpinned: wherever the focus is");
        focus.set_overlay(false);
        focus.pin_overlay(Some(PaneId(2)));
        assert!(!focus.overlay(), "nothing open");
    }

    #[test]
    fn clicks_find_the_pane_under_them() {
        let focus = SharedFocus::default();
        assert_eq!(focus.pane_at(0, 0), None, "no layout yet");
        focus.set_panes(vec![
            (PaneId(1), Rect::new(0, 0, 10, 5)),
            (PaneId(2), Rect::new(11, 0, 10, 5)),
        ]);
        assert_eq!(focus.pane_at(12, 4), Some(PaneId(2)));
        assert_eq!(focus.pane_at(10, 0), None, "divider");
    }

    #[test]
    fn the_wheel_finds_the_view_under_it() {
        let focus = SharedFocus::default();
        assert_eq!(focus.view_at(0, 0), None, "no layout yet");
        let right = FocusView {
            pane: Some(PaneId(2)),
            x: 11,
            cols: 10,
            rows: 5,
            modes: ModeFlags::ALT_SCREEN,
            ..FocusView::default()
        };
        focus.set_views(vec![
            FocusView {
                pane: Some(PaneId(1)),
                cols: 10,
                rows: 5,
                ..FocusView::default()
            },
            right,
        ]);
        assert_eq!(focus.view_at(12, 4), Some(right));
        assert_eq!(focus.view_at(10, 0), None, "divider");
        assert_eq!(focus.view_at(12, 5), None, "below the panes");
    }

    #[test]
    fn wait_pane_sees_a_later_focus_and_gives_up_without_one() {
        let focus = std::sync::Arc::new(SharedFocus::default());
        assert_eq!(focus.wait_pane(Duration::from_millis(20)), None);
        let setter = std::sync::Arc::clone(&focus);
        let t = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            setter.set(&FocusView {
                pane: Some(PaneId(2)),
                ..FocusView::default()
            });
        });
        assert_eq!(focus.wait_pane(Duration::from_secs(5)), Some(PaneId(2)));
        t.join().expect("setter");
    }
}
