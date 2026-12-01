//! Agent glyphs in the app's colours: animating the sidebar's (dressing
//! each row with its look for this frame, and asking for frames only
//! while one is moving), and the status line's still ones.

use std::time::Instant;

use monarch_core::{Rgb, Theme, ThemeConfig};

use super::AttachApp;
use crate::client::{ANIMATION_STEP, GlyphAnimator, GlyphKey};
use crate::{GlyphLook, SidebarGroup, SidebarRow, SubagentRow, TabLabel};

/// The app's animation state: what is animating, in which colours, and
/// when the next frame is due.
#[derive(Debug)]
pub(super) struct Glyphs {
    animator: GlyphAnimator,
    /// `None` under `NO_COLOR`.
    theme: Option<Theme>,
    /// When the next animation frame is due.
    pub(super) next_frame: Instant,
}

impl Glyphs {
    /// The colours in use; `None` under `NO_COLOR`.
    pub(super) fn theme(&self) -> Option<&Theme> {
        self.theme.as_ref()
    }

    /// Colours chosen by `config` for a host with `background`.
    pub(super) fn new(background: Option<Rgb>, config: &ThemeConfig) -> Self {
        let now = Instant::now();
        Self {
            animator: GlyphAnimator::new(now),
            theme: theme_for(background, config),
            next_frame: now,
        }
    }

    /// Switches to the colours `config` now chooses.
    pub(super) fn retheme(&mut self, background: Option<Rgb>, config: &ThemeConfig) {
        self.theme = theme_for(background, config);
    }
}

impl AttachApp {
    /// Requests a frame when a glyph would change: animations are on, the
    /// sidebar is shown and the mouse is Monarch's (frames while the host
    /// terminal owns the mouse could disturb its native selection).
    pub(super) fn animate(&mut self) {
        if self.animate_welcome() {
            return;
        }
        if !self.opts.animations || self.passthrough || self.state.left() == 0 {
            return;
        }
        let now = Instant::now();
        let glyphs = &mut self.glyphs;
        if now >= glyphs.next_frame && glyphs.animator.moving(now) {
            self.dirty = true;
            glyphs.next_frame = now + ANIMATION_STEP;
        }
    }

    /// Sets every row's glyph look for this frame, and each sub-agent's
    /// under it, animated the same way.
    pub(super) fn dress(&mut self, groups: &mut [SidebarGroup]) {
        let now = Instant::now();
        let glyphs = &mut self.glyphs;
        let rows = groups.iter().flat_map(|g| &g.rows);
        let keyed = rows.flat_map(|r| {
            let children = r.subagents.iter().map(|c| (child_key(r, c), c.state));
            std::iter::once((GlyphKey::Pane(r.pane), r.state)).chain(children)
        });
        glyphs.animator.observe(keyed, now);
        let animate = self.opts.animations && !self.passthrough;
        let theme = glyphs.theme.as_ref();
        for row in groups.iter_mut().flat_map(|g| &mut g.rows) {
            let look = |key: &GlyphKey| glyphs.animator.look(key, now, theme, animate);
            row.look = Some(look(&GlyphKey::Pane(row.pane)));
            for i in 0..row.subagents.len() {
                let key = child_key(row, &row.subagents[i]);
                row.subagents[i].look = Some(look(&key));
            }
        }
    }
}

impl AttachApp {
    /// The status line's tabs, each marked with the still glyph of its
    /// most urgent state needing the user, and the shown tab's index.
    pub(super) fn status_tabs(&self) -> (Vec<TabLabel>, usize) {
        let theme = self.glyphs.theme.as_ref();
        let (labels, active) = self.state.tab_labels();
        let marks = self.state.tab_attention();
        let tabs = labels
            .into_iter()
            .zip(marks)
            .map(|(text, mark)| TabLabel {
                text,
                mark: mark.map(|s| GlyphAnimator::resting(s, theme)),
            })
            .collect();
        (tabs, active)
    }

    /// The status line's attention badge: how many agents wait in each
    /// state, as still glyphs.
    pub(super) fn attention_badge(&self) -> Vec<(GlyphLook, usize)> {
        let theme = self.glyphs.theme.as_ref();
        let counts = self.state.attention_counts().into_iter();
        counts
            .map(|(s, n)| (GlyphAnimator::resting(s, theme), n))
            .collect()
    }
}

/// The key `child`'s glyph animates under, in `row`'s pane.
fn child_key(row: &SidebarRow, child: &SubagentRow) -> GlyphKey {
    GlyphKey::Subagent(row.pane, child.id.clone())
}

/// The theme `config` picks for a host with `background`, or none under
/// `NO_COLOR`. Its warnings were shown when the config was read.
fn theme_for(background: Option<Rgb>, config: &ThemeConfig) -> Option<Theme> {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    (!no_color).then(|| config.resolve(background).0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_follows_the_host_background() {
        if std::env::var_os("NO_COLOR").is_some() {
            return;
        }
        let config = ThemeConfig::default();
        let light = theme_for(Some(Rgb::new(255, 255, 255)), &config);
        assert_eq!(light, Some(Theme::light()));
        assert_eq!(theme_for(None, &config), Some(Theme::dark()));
        let fixed = ThemeConfig {
            auto_switch: false,
            name: "catppuccin-latte".into(),
            ..config
        };
        assert_eq!(theme_for(None, &fixed), Theme::named("catppuccin-latte"));
    }
}
