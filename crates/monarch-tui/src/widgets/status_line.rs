//! The one-row bar that shows you are inside Monarch: session, tabs, hint.

use monarch_core::Key;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::Widget;

use super::{Chrome, GlyphLook, MouseOwner, TabLabel};

/// Session, tab bar, what needs the user, and the key hint, on the
/// theme's bar colour with the shown tab and a waiting prefix in its
/// accent. Tabs with an agent waiting carry its state's glyph, and a badge
/// counts the waiting agents by state. Without a theme the bar is reverse
/// video and the shown tab and the glyphs the runs that are not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusLine<'a> {
    /// Session name.
    pub session: &'a str,
    /// One label per tab (`1 vim`), marked when it needs the user.
    pub tabs: &'a [TabLabel],
    /// Index of the shown tab in `tabs`.
    pub active_tab: usize,
    /// How many agents wait in each state, most urgent first (`◆2 ✓1`).
    pub attention: &'a [(GlyphLook, usize)],
    /// The prefix as configured, e.g. `ctrl+b`.
    pub prefix: &'a str,
    /// The key bound to detach, if any, for the hint.
    pub detach: Option<Key>,
    /// The prefix was pressed and Monarch waits for a command key.
    pub pending: bool,
    /// A short notice (e.g. "copied 12 characters") shown instead of the
    /// hint for a moment.
    pub message: Option<&'a str>,
    /// Who has the mouse, always shown (room permitting) so clicks that
    /// do nothing in Monarch make sense.
    pub mouse: MouseOwner,
    /// The colours.
    pub chrome: Chrome<'a>,
}

impl StatusLine<'_> {
    /// Which badges fit beside the session name and the hint, which is
    /// always kept: the attention badge first, then the mouse badge.
    fn badges(&self, width: u16, hint: &str) -> (bool, bool) {
        let head = format!(" monarch │ {} │", self.session);
        let mut used = head.chars().count() + hint.chars().count();
        let room = usize::from(width);
        let attention = self.attention_width();
        let show_attention = attention > 0 && used + attention <= room;
        if show_attention {
            used += attention;
        }
        (
            show_attention,
            used + self.mouse.badge().chars().count() <= room,
        )
    }

    /// Cells the attention badge takes: ` ◆2 ✓1 │`, or none.
    fn attention_width(&self) -> usize {
        if self.attention.is_empty() {
            return 0;
        }
        let counts: usize = self
            .attention
            .iter()
            .map(|(_, n)| 2 + n.to_string().len())
            .sum();
        counts + 2
    }

    fn hint(&self) -> String {
        if !self.pending
            && let Some(message) = self.message.filter(|m| !m.is_empty())
        {
            return format!(" {message} ");
        }
        let lead = if self.pending {
            "PREFIX │"
        } else {
            self.prefix
        };
        match self.detach {
            Some(key) => format!(" {lead} {key} detach "),
            None => format!(" {lead} "),
        }
    }

    /// Session name then tabs, from the row's start up to `end`.
    fn draw_left(&self, row: Rect, end: u16, buf: &mut Buffer) {
        let base = self.chrome.bar();
        let mut pen = Pen {
            x: row.x,
            y: row.y,
            end,
        };
        pen.put(
            buf,
            &format!(" monarch │ {} │", self.session),
            base.add_modifier(Modifier::BOLD),
        );
        for (i, tab) in self.tabs.iter().enumerate() {
            let shown = i == self.active_tab;
            let style = if shown { self.chrome.accent() } else { base };
            pen.put(buf, " ", base);
            pen.put(buf, " ", style);
            if let Some(look) = tab.mark {
                let mark = if shown { style } else { mark_style(look, base) };
                pen.put(buf, &look.symbol.to_string(), mark);
                pen.put(buf, " ", style);
            }
            pen.put(buf, &format!("{} ", tab.text), style);
        }
    }

    /// The attention badge, from `pen`'s place.
    fn draw_attention(&self, pen: &mut Pen, buf: &mut Buffer) {
        let base = self.chrome.bar();
        for (look, n) in self.attention {
            pen.put(buf, " ", base);
            pen.put(buf, &look.symbol.to_string(), mark_style(*look, base));
            pen.put(buf, &n.to_string(), base);
        }
        pen.put(buf, " │", base);
    }
}

/// Where the next text goes on the row, and where it must stop.
struct Pen {
    x: u16,
    y: u16,
    end: u16,
}

impl Pen {
    fn put(&mut self, buf: &mut Buffer, text: &str, style: Style) {
        let room = usize::from(self.end.saturating_sub(self.x));
        self.x = buf.set_stringn(self.x, self.y, text, room, style).0;
    }
}

/// A state glyph on the bar: in its colour, else (`NO_COLOR`) standing
/// out of the reversed bar as plain bold text.
fn mark_style(look: GlyphLook, base: Style) -> Style {
    match look.color {
        Some(c) if look.bold => base.fg(Chrome::color(c)).add_modifier(Modifier::BOLD),
        Some(c) => base.fg(Chrome::color(c)),
        None => base
            .remove_modifier(Modifier::REVERSED)
            .add_modifier(Modifier::BOLD),
    }
}

impl Widget for StatusLine<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let base = self.chrome.bar();
        let row = Rect { height: 1, ..area };
        buf.set_style(row, base);
        let hint = self.hint();
        let (attention, mouse) = self.badges(row.width, &hint);
        let badge = if mouse { self.mouse.badge() } else { "" };
        let width = [badge, hint.as_str()]
            .iter()
            .map(|s| s.chars().count())
            .sum::<usize>()
            + if attention { self.attention_width() } else { 0 };
        let width = u16::try_from(width).unwrap_or(u16::MAX).min(row.width);
        let right_x = row.right() - width;
        self.draw_left(row, right_x, buf);
        let mut pen = Pen {
            x: right_x,
            y: row.y,
            end: row.right(),
        };
        if attention {
            self.draw_attention(&mut pen, buf);
        }
        pen.put(buf, badge, base);
        let hint_style = if self.pending {
            self.chrome.accent()
        } else {
            base
        };
        pen.put(buf, &hint, hint_style);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn draw(line: StatusLine<'_>, width: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(width, 1)).expect("terminal");
        term.draw(|f| f.render_widget(line, f.area()))
            .expect("draw");
        let buf = term.backend().buffer();
        (0..width)
            .map(|x| buf[(x, 0)].symbol().to_owned())
            .collect()
    }

    fn line(tabs: &[TabLabel], pending: bool) -> StatusLine<'_> {
        StatusLine {
            session: "main",
            tabs,
            active_tab: 0,
            attention: &[],
            prefix: "ctrl+b",
            detach: Some(Key::Char('d')),
            pending,
            message: None,
            mouse: MouseOwner::Monarch,
            chrome: Chrome::default(),
        }
    }

    fn tabs() -> Vec<TabLabel> {
        vec![TabLabel::new("1 vim"), TabLabel::new("2 zsh")]
    }

    fn marked() -> Vec<TabLabel> {
        let mut tabs = tabs();
        tabs[1].mark = Some(GlyphLook::plain('◆'));
        tabs
    }

    #[test]
    fn a_waiting_tab_carries_its_glyph() {
        let tabs = marked();
        insta::assert_snapshot!(draw(line(&tabs, false), 80), @" monarch │ main │  1 vim   ◆ 2 zsh             mouse: monarch │ ctrl+b d detach ");
    }

    #[test]
    fn the_badge_counts_waiting_agents_before_the_mouse_badge() {
        let tabs = marked();
        let counts = [(GlyphLook::plain('◆'), 2), (GlyphLook::plain('✓'), 1)];
        let waiting = StatusLine {
            attention: &counts,
            ..line(&tabs, false)
        };
        insta::assert_snapshot!(draw(waiting, 80), @" monarch │ main │  1 vim   ◆ 2 zsh     ◆2 ✓1 │ mouse: monarch │ ctrl+b d detach ");
        insta::assert_snapshot!(draw(waiting, 50), @" monarch │ main │  1 vim  ◆2 ✓1 │ ctrl+b d detach ");
        insta::assert_snapshot!(draw(waiting, 20), @" mo ctrl+b d detach ");
    }

    #[test]
    fn marks_stand_out_in_colour_or_without_it() {
        let theme = monarch_core::Theme::dark();
        let tabs = marked();
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
        let mut look = GlyphLook::plain('◆');
        look.color = Some(theme.blocked_from);
        look.bold = true;
        let mut themed_tabs = tabs.clone();
        themed_tabs[1].mark = Some(look);
        let themed = StatusLine {
            chrome: Chrome::new(Some(&theme)),
            ..line(&themed_tabs, false)
        };
        themed.render(buf.area, &mut buf);
        let glyph = &buf[(27, 0)];
        assert_eq!(glyph.symbol(), "◆");
        assert_eq!(glyph.fg, Chrome::color(theme.blocked_from));
        assert_eq!(glyph.bg, Chrome::color(theme.bar), "on the bar");
        let mut plain = Buffer::empty(Rect::new(0, 0, 80, 1));
        line(&tabs, false).render(plain.area, &mut plain);
        let glyph = &plain[(27, 0)];
        assert!(
            !glyph.modifier.contains(Modifier::REVERSED),
            "out of the bar"
        );
        assert!(glyph.modifier.contains(Modifier::BOLD));
        assert!(plain[(28, 0)].modifier.contains(Modifier::REVERSED));
        let shown = StatusLine {
            active_tab: 1,
            ..line(&tabs, false)
        };
        shown.render(plain.area, &mut plain);
        assert!(
            !plain[(27, 0)].modifier.contains(Modifier::REVERSED),
            "in the shown tab's style"
        );
    }

    #[test]
    fn shows_session_tabs_and_hint() {
        let tabs = tabs();
        insta::assert_snapshot!(draw(line(&tabs, false), 80), @" monarch │ main │  1 vim   2 zsh               mouse: monarch │ ctrl+b d detach ");
    }

    #[test]
    fn the_shown_tab_is_not_reversed() {
        let tabs = tabs();
        let mut term = Terminal::new(TestBackend::new(80, 1)).expect("terminal");
        let second = StatusLine {
            active_tab: 1,
            ..line(&tabs, false)
        };
        term.draw(|f| f.render_widget(second, f.area()))
            .expect("draw");
        let buf = term.backend().buffer();
        assert!(buf[(20, 0)].modifier.contains(Modifier::REVERSED), "tab 1");
        assert!(!buf[(28, 0)].modifier.contains(Modifier::REVERSED), "tab 2");
    }

    #[test]
    fn pending_prefix_is_announced() {
        insta::assert_snapshot!(draw(line(&[], true), 40), @" monarch │ main │     PREFIX │ d detach ");
    }

    #[test]
    fn the_hint_follows_the_keymap() {
        let herdr = StatusLine {
            detach: Some(Key::Char('q')),
            ..line(&[], false)
        };
        insta::assert_snapshot!(draw(herdr, 40), @" monarch │ main │       ctrl+b q detach ");
        let unbound = StatusLine {
            detach: None,
            ..line(&[], true)
        };
        insta::assert_snapshot!(draw(unbound, 30), @" monarch │ main │    PREFIX │ ");
    }

    #[test]
    fn narrow_terminals_keep_the_hint() {
        let tabs = tabs();
        insta::assert_snapshot!(draw(line(&tabs, false), 20), @" mo ctrl+b d detach ");
    }

    #[test]
    fn a_message_replaces_the_hint_until_the_prefix_is_pressed() {
        let tabs = tabs();
        let with = StatusLine {
            message: Some("copied 5 characters"),
            ..line(&tabs, false)
        };
        insta::assert_snapshot!(draw(with, 80), @" monarch │ main │  1 vim   2 zsh           mouse: monarch │ copied 5 characters ");
        let pending = StatusLine {
            pending: true,
            ..with
        };
        assert!(draw(pending, 60).contains("PREFIX"));
    }

    #[test]
    fn the_mouse_badge_stays_beside_notices_and_the_prefix() {
        let tabs = tabs();
        let mouse = StatusLine {
            mouse: MouseOwner::Terminal,
            ..line(&tabs, false)
        };
        insta::assert_snapshot!(draw(mouse, 60), @" monarch │ main │  1 vim  mouse: terminal │ ctrl+b d detach ");
        let noticed = StatusLine {
            message: Some("mouse: terminal"),
            ..mouse
        };
        assert!(draw(noticed, 60).contains("mouse: terminal │ mouse: terminal"));
        let pending = StatusLine {
            pending: true,
            ..mouse
        };
        assert!(draw(pending, 60).contains("mouse: terminal │ PREFIX │"));
    }

    #[test]
    fn the_whole_row_is_reversed() {
        let mut term = Terminal::new(TestBackend::new(30, 1)).expect("terminal");
        term.draw(|f| f.render_widget(line(&[], false), f.area()))
            .expect("draw");
        let cell = &term.backend().buffer()[(15, 0)];
        assert!(cell.modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn a_theme_colours_the_bar_and_the_shown_tab() {
        let theme = monarch_core::Theme::light();
        let tabs = tabs();
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
        let themed = StatusLine {
            active_tab: 1,
            chrome: Chrome::new(Some(&theme)),
            ..line(&tabs, true)
        };
        themed.render(buf.area, &mut buf);
        let bar = Chrome::color(theme.bar);
        assert_eq!(buf[(20, 0)].bg, bar, "tab 1");
        assert_eq!(buf[(28, 0)].bg, Chrome::color(theme.accent), "tab 2");
        assert_eq!(buf[(79, 0)].bg, Chrome::color(theme.accent), "PREFIX");
        assert!(!buf[(20, 0)].modifier.contains(Modifier::REVERSED));
    }
}
