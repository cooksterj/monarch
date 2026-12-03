//! Animates the sidebar's agent-state glyphs: a dot breathing in
//! brightness while working (its size can't change smoothly in a cell, so
//! it changes only when there is no colour to pulse), a diamond fading
//! between dark yellow and brown while waiting,
//! and a check that brightens once when an agent finishes, then rests
//! soft and plain once the user has seen it.
//!
//! Pure: the caller passes the time, so frames are testable. Only glyph
//! cells change between frames, so an animation frame costs the host a
//! few bytes.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use monarch_core::{AgentState, Theme};

use super::GlyphKey;
use crate::GlyphLook;

/// Time between animation frames.
pub const ANIMATION_STEP: Duration = Duration::from_millis(100);
/// One full pulse of the working dot, small to large and back.
const PULSE: Duration = Duration::from_millis(1600);
/// One fade of the waiting diamond, there and back.
const FADE: Duration = Duration::from_millis(2000);
/// How long a finished check takes to reach full brightness.
const SETTLE: Duration = Duration::from_millis(1200);
/// The working dot, smallest to largest: its pulse without colour.
const DOTS: [char; 4] = ['·', '•', '●', '•'];

/// What each shown glyph's agent (a pane's, or a sub-agent inside it)
/// is doing and since when.
#[derive(Debug, Clone)]
pub struct GlyphAnimator {
    epoch: Instant,
    seen: BTreeMap<GlyphKey, (AgentState, Instant)>,
}

impl GlyphAnimator {
    /// An animator whose shared pulse starts at `now`.
    #[must_use]
    pub fn new(now: Instant) -> Self {
        Self {
            epoch: now,
            seen: BTreeMap::new(),
        }
    }

    /// Records the shown glyphs' states; a changed state restarts its
    /// one-off animation, and glyphs not listed are forgotten.
    pub fn observe(
        &mut self,
        glyphs: impl IntoIterator<Item = (GlyphKey, AgentState)>,
        now: Instant,
    ) {
        let mut seen = BTreeMap::new();
        for (key, state) in glyphs {
            let since = match self.seen.get(&key) {
                Some(&(old, since)) if old == state => since,
                _ => now,
            };
            seen.insert(key, (state, since));
        }
        self.seen = seen;
    }

    /// Whether a later frame would look different.
    #[must_use]
    pub fn moving(&self, now: Instant) -> bool {
        self.seen.values().any(|&(state, since)| match state {
            AgentState::Working | AgentState::Blocked => true,
            // One frame past the end, so the settled look is drawn.
            AgentState::Done => now.duration_since(since) <= SETTLE + ANIMATION_STEP,
            _ => false,
        })
    }

    /// How `key`'s glyph looks at `now`: in `theme`'s colours (none for
    /// `NO_COLOR`), animated or at rest.
    #[must_use]
    pub fn look(
        &self,
        key: &GlyphKey,
        now: Instant,
        theme: Option<&Theme>,
        animate: bool,
    ) -> GlyphLook {
        let Some(&(state, since)) = self.seen.get(key) else {
            return GlyphLook::plain(AgentState::Unknown.glyph());
        };
        let clock = (now.duration_since(self.epoch), now.duration_since(since));
        styled(state, theme, animate.then_some(clock))
    }

    /// How `state`'s glyph looks when still: what the status line marks
    /// tabs with, which never animate.
    #[must_use]
    pub fn resting(state: AgentState, theme: Option<&Theme>) -> GlyphLook {
        styled(state, theme, None)
    }
}

/// `state`'s glyph in `theme`'s colours; animated when given the time
/// since the shared pulse began and since the state began, else at rest.
fn styled(
    state: AgentState,
    theme: Option<&Theme>,
    clock: Option<(Duration, Duration)>,
) -> GlyphLook {
    let animate = clock.is_some();
    let (run, since) = clock.unwrap_or_default();
    let mut look = GlyphLook::plain(state.glyph());
    let (color, bold) = match (state, theme) {
        (AgentState::Working, theme) => {
            let wave = if animate { wave(run, PULSE) } else { 1.0 };
            if animate && theme.is_none() {
                look.symbol = DOTS[phase(run, PULSE, DOTS.len())];
            }
            (
                theme.map(|t| t.working.lerp(dim(t.working), 1.0 - wave)),
                false,
            )
        }
        (AgentState::Blocked, theme) => {
            let wave = if animate { wave(run, FADE) } else { 0.0 };
            (theme.map(|t| t.blocked_from.lerp(t.blocked_to, wave)), true)
        }
        (AgentState::Done, theme) => {
            let t = if animate {
                fraction(since, SETTLE)
            } else {
                1.0
            };
            (
                theme.map(|th| th.done_from.lerp(th.done_to, t)),
                t >= 1.0 || theme.is_none(),
            )
        }
        (AgentState::Finished, theme) => (theme.map(|t| t.done_from), false),
        // Still at work, but not in this turn: the working colour, still.
        (AgentState::Background, theme) => (theme.map(|t| dim(t.working)), false),
        (AgentState::Error, theme) => (theme.map(|t| t.error), true),
        _ => (None, false),
    };
    look.color = color;
    look.bold = bold;
    look
}

/// Half brightness of `c`, the pulse's low point.
fn dim(c: monarch_core::Rgb) -> monarch_core::Rgb {
    c.lerp(monarch_core::Rgb::new(0, 0, 0), 0.5)
}

/// 0 → 1 → 0 over each `period`, on a cosine: it slows into each end
/// and turns gently, where a straight line would tick at the turns.
fn wave(run: Duration, period: Duration) -> f32 {
    let x = fraction_of_cycle(run, period);
    0.5 - 0.5 * (std::f32::consts::TAU * x).cos()
}

/// Which of `n` equal steps of `period` `run` falls in.
fn phase(run: Duration, period: Duration, n: usize) -> usize {
    // A fraction in 0..1 times a small count, so the cast cannot overflow.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let step = (fraction_of_cycle(run, period) * n as f32) as usize;
    step.min(n - 1)
}

/// How far into the current `period` `run` is, 0..1.
fn fraction_of_cycle(run: Duration, period: Duration) -> f32 {
    let period_ms = period.as_millis().max(1);
    #[allow(clippy::cast_precision_loss)]
    let x = (run.as_millis() % period_ms) as f32 / period_ms as f32;
    x
}

/// `elapsed` as a fraction of `total`, capped at 1.
fn fraction(elapsed: Duration, total: Duration) -> f32 {
    (elapsed.as_secs_f32() / total.as_secs_f32()).min(1.0)
}

#[cfg(test)]
mod tests {
    use monarch_core::PaneId;

    use super::*;

    fn animator(state: AgentState) -> (GlyphAnimator, Instant) {
        let start = Instant::now();
        let mut animator = GlyphAnimator::new(start);
        animator.observe([(PaneId(1).into(), state)], start);
        (animator, start)
    }

    fn at(animator: &GlyphAnimator, start: Instant, ms: u64) -> GlyphLook {
        let theme = Theme::dark();
        animator.look(
            &PaneId(1).into(),
            start + Duration::from_millis(ms),
            Some(&theme),
            true,
        )
    }

    #[test]
    fn a_subagent_keeps_its_own_animation_beside_its_pane() {
        let start = Instant::now();
        let mut animator = GlyphAnimator::new(start);
        let pane = GlyphKey::Pane(PaneId(1));
        let child = GlyphKey::Subagent(PaneId(1), "a1".into());
        animator.observe(
            [
                (pane.clone(), AgentState::Working),
                (child.clone(), AgentState::Working),
            ],
            start,
        );
        let later = start + Duration::from_millis(600);
        animator.observe(
            [
                (pane.clone(), AgentState::Working),
                (child.clone(), AgentState::Done),
            ],
            later,
        );
        let theme = Theme::dark();
        let done = animator.look(&child, later, Some(&theme), true);
        assert_eq!(done.symbol, AgentState::Done.glyph());
        assert_eq!(done.color, Some(theme.done_from), "its check starts dim");
        assert!(animator.moving(later + SETTLE), "still settling");
        let working = animator.look(&pane, later, Some(&theme), true);
        assert_ne!(working.color, done.color, "the parent still pulses");
        animator.observe([(pane, AgentState::Working)], later);
        let gone = animator.look(&child, later, Some(&theme), true);
        assert_eq!(gone.symbol, AgentState::Unknown.glyph(), "forgotten");
    }

    #[test]
    fn working_breathes_in_brightness_at_one_size() {
        let (animator, start) = animator(AgentState::Working);
        let symbols: Vec<char> = [0, 400, 800, 1200, 1600]
            .map(|ms| at(&animator, start, ms).symbol)
            .into();
        assert_eq!(symbols, ['●'; 5], "a cell can't grow smoothly");
        let (dim, bright) = (
            at(&animator, start, 0).color,
            at(&animator, start, 800).color,
        );
        assert_eq!(bright, Some(Theme::dark().working));
        assert_ne!(dim, bright);
        assert_eq!(at(&animator, start, 1600).color, dim, "and back");
        assert!(animator.moving(start));
    }

    #[test]
    fn pulses_ease_into_their_turns() {
        let red = |ms| wave(Duration::from_millis(ms), PULSE);
        let at_turn = red(100) - red(0);
        let mid_way = red(500) - red(400);
        assert!(
            at_turn < mid_way / 3.0,
            "slow near the dim end: {at_turn} vs {mid_way}"
        );
        assert!((red(800) - 1.0).abs() < 1e-6, "full at the middle");
        assert!(red(700) < 1.0 && red(900) < 1.0, "a turn, not a plateau");
        let fade = |ms| wave(Duration::from_millis(ms), FADE);
        assert!((fade(500) - 0.5).abs() < 1e-6, "halfway at a quarter");
    }

    #[test]
    fn without_colour_the_dot_still_grows_and_shrinks() {
        let (animator, start) = animator(AgentState::Working);
        let symbols: Vec<char> = [0, 400, 800, 1200, 1600]
            .map(|ms| {
                let at = start + Duration::from_millis(ms);
                animator.look(&PaneId(1).into(), at, None, true).symbol
            })
            .into();
        assert_eq!(symbols, ['·', '•', '●', '•', '·']);
    }

    #[test]
    fn waiting_fades_from_yellow_to_brown_and_back() {
        let (animator, start) = animator(AgentState::Blocked);
        let theme = Theme::dark();
        assert_eq!(at(&animator, start, 0).color, Some(theme.blocked_from));
        assert_eq!(at(&animator, start, 1000).color, Some(theme.blocked_to));
        assert_eq!(at(&animator, start, 2000).color, Some(theme.blocked_from));
        assert!(at(&animator, start, 500).bold);
    }

    #[test]
    fn done_brightens_once_then_rests_bold() {
        let (mut animator, start) = animator(AgentState::Done);
        let theme = Theme::dark();
        let first = at(&animator, start, 0);
        assert_eq!(
            (first.symbol, first.color, first.bold),
            ('✓', Some(theme.done_from), false)
        );
        let settled = at(&animator, start, 1500);
        assert_eq!((settled.color, settled.bold), (Some(theme.done_to), true));
        assert!(
            !animator.moving(start + Duration::from_millis(1500)),
            "stops redrawing"
        );
        animator.observe(
            [(PaneId(1).into(), AgentState::Done)],
            start + Duration::from_secs(5),
        );
        assert!(
            at(&animator, start, 5000).bold,
            "an unchanged state keeps its start"
        );
    }

    #[test]
    fn a_seen_finish_is_a_soft_still_check() {
        let (animator, start) = animator(AgentState::Finished);
        let look = at(&animator, start, 0);
        assert_eq!(
            (look.symbol, look.color, look.bold),
            ('✓', Some(Theme::dark().done_from), false)
        );
        assert!(!animator.moving(start), "nothing to animate");
        let plain = animator.look(&PaneId(1).into(), start, None, true);
        assert_eq!(plain, GlyphLook::plain('✓'), "no reverse video");
    }

    #[test]
    fn resting_looks_match_a_settled_still_glyph() {
        let theme = Theme::dark();
        let (animator, start) = animator(AgentState::Done);
        let settled = animator.look(&PaneId(1).into(), start, Some(&theme), false);
        let resting = GlyphAnimator::resting(AgentState::Done, Some(&theme));
        assert_eq!(resting, settled);
        assert_eq!(resting.color, Some(theme.done_to), "fully settled");
        let blocked = GlyphAnimator::resting(AgentState::Blocked, Some(&theme));
        assert_eq!((blocked.symbol, blocked.bold), ('◆', true));
        let error = GlyphAnimator::resting(AgentState::Error, None);
        assert_eq!((error.symbol, error.color), ('✗', None), "NO_COLOR");
        let background = GlyphAnimator::resting(AgentState::Background, Some(&theme));
        assert_eq!(
            (background.symbol, background.color, background.bold),
            ('◐', Some(dim(theme.working)), false),
            "a quiet working colour"
        );
    }

    #[test]
    fn still_and_colourless_modes() {
        let (animator, start) = animator(AgentState::Working);
        let still = animator.look(&PaneId(1).into(), start, Some(&Theme::dark()), false);
        assert_eq!(
            (still.symbol, still.color),
            ('●', Some(Theme::dark().working))
        );
        let plain = animator.look(&PaneId(1).into(), start, None, true);
        assert_eq!((plain.symbol, plain.color), ('·', None));
        let error = animator.look(&PaneId(9).into(), start, None, true);
        assert_eq!(error, GlyphLook::plain('$'), "unknown panes are shells");
        let (idle, _) = self::animator(AgentState::Idle);
        assert!(!idle.moving(start), "idle panes never redraw");
    }
}
