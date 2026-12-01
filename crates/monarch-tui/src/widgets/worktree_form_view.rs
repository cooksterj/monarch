//! Draws the new-worktree form: a small box near the top with the branch
//! being typed, what to start in it, and how the last attempt went.

use monarch_core::{AgentId, Theme};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Widget;

use super::PopupFrame;
use crate::{Chrome, WorktreeForm, worktree_choices};

/// Widest the box gets.
const WIDTH: u16 = 60;
/// Border, branch, start and border; messages take the rows below.
const CHROME: u16 = 4;
/// Most rows a message wraps onto.
const MESSAGE_ROWS: usize = 3;
/// Where the values start, after the labels.
const VALUE_X: u16 = 9;
const KEYS: &str = " tab choose · enter create · esc cancel ";
/// From the ask composer the agents are already chosen.
const ASK_KEYS: &str = " enter create · esc cancel ";

/// The form as drawn over the panes.
#[derive(Debug, Clone, Copy)]
pub struct WorktreeFormView<'a> {
    /// What to draw.
    pub form: &'a WorktreeForm,
    /// Colours, or `None` for no colour.
    pub theme: Option<&'a Theme>,
}

impl WorktreeFormView<'_> {
    /// Where the box goes inside `area`: centred, a little below the top,
    /// tall enough for the message.
    #[must_use]
    pub fn placement(&self, area: Rect) -> Rect {
        let width = WIDTH.min(area.width);
        let rows = self.message_lines(width.saturating_sub(4)).len();
        let height = (CHROME + u16::try_from(rows).unwrap_or(0)).min(area.height);
        Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 5,
            width,
            height,
        )
    }

    /// Where the cursor sits: after the branch name.
    #[must_use]
    pub fn cursor(&self, area: Rect) -> Position {
        let inner = inner(self.placement(area));
        let typed = u16::try_from(Line::from(self.form.name()).width()).unwrap_or(u16::MAX);
        let x = inner.x.saturating_add(VALUE_X).saturating_add(typed);
        Position::new(x.min(inner.right().saturating_sub(1)), inner.y)
    }

    /// The choices in a row, scrolled so the chosen one shows when they
    /// don't all fit in `room`.
    fn draw_choices(&self, x: u16, y: u16, room: u16, buf: &mut Buffer) {
        let labels: Vec<String> = worktree_choices()
            .iter()
            .map(|c| format!(" {} ", c.as_ref().map_or("shell", AgentId::as_str)))
            .collect();
        let chosen = self.form.choice().min(labels.len().saturating_sub(1));
        let width = |l: &[String]| l.iter().map(|s| s.chars().count() + 1).sum::<usize>();
        let first = (0..=chosen)
            .find(|&f| width(&labels[f..=chosen]) <= usize::from(room))
            .unwrap_or(chosen);
        let end = x.saturating_add(room).min(buf.area.right());
        let mut x = x;
        for (i, label) in labels.iter().enumerate().skip(first) {
            let style = if i == chosen {
                Style::new().add_modifier(Modifier::REVERSED)
            } else {
                Style::new()
            };
            let room = usize::from(end.saturating_sub(x));
            if label.chars().count() > room && i != chosen {
                break;
            }
            x = buf.set_stringn(x, y, label, room, style).0 + 1;
        }
    }

    /// The message wrapped at spaces into lines of at most `width`
    /// characters (a longer word is cut).
    fn message_lines(&self, width: u16) -> Vec<String> {
        let Some((text, _)) = self.message() else {
            return Vec::new();
        };
        let width = usize::from(width.max(1));
        let mut lines: Vec<String> = Vec::new();
        for word in text.split(' ') {
            match lines.last_mut() {
                Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => {
                    let chars: Vec<char> = word.chars().collect();
                    lines.extend(chars.chunks(width).map(|c| c.iter().collect::<String>()));
                }
            }
        }
        lines.truncate(MESSAGE_ROWS);
        lines
    }

    fn message(&self) -> Option<(&str, Style)> {
        let dim = Style::new().add_modifier(Modifier::DIM);
        if let Some(why) = self.form.error() {
            let red = self
                .theme
                .map_or(Style::new().add_modifier(Modifier::BOLD), |t| {
                    Style::new().fg(Chrome::color(t.error))
                });
            return Some((why, red));
        }
        self.form.busy().then_some(("creating the worktree…", dim))
    }
}

impl Widget for WorktreeFormView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let popup = self.placement(area);
        if popup.width < VALUE_X + 8 || popup.height < CHROME {
            return;
        }
        let dim = Style::new().add_modifier(Modifier::DIM);
        let asked = self.form.asked_agents();
        let (title, keys) = match asked {
            Some(kinds) if kinds.len() > 1 => (" new worktree for each agent ", ASK_KEYS),
            Some(_) => (" new worktree ", ASK_KEYS),
            None => (" new worktree ", KEYS),
        };
        let inner = PopupFrame::new(Chrome::new(self.theme))
            .title(title)
            .footer(keys)
            .draw(popup, buf);
        let room = inner.width.saturating_sub(VALUE_X);
        let value_x = inner.x + VALUE_X;
        buf.set_string(inner.x + 1, inner.y, "branch", dim);
        buf.set_stringn(
            value_x,
            inner.y,
            self.form.name(),
            usize::from(room),
            Style::new(),
        );
        buf.set_string(inner.x + 1, inner.y + 1, "start", dim);
        match asked {
            Some(kinds) => {
                let line = asked_line(kinds);
                buf.set_stringn(value_x, inner.y + 1, line, usize::from(room), Style::new());
            }
            None => self.draw_choices(value_x - 1, inner.y + 1, room + 1, buf),
        }
        let style = self.message().map_or(dim, |(_, style)| style);
        let lines = self.message_lines(inner.width.saturating_sub(2));
        for (row, line) in (inner.y + 2..inner.bottom()).zip(lines) {
            buf.set_string(inner.x + 1, row, line, style);
        }
    }
}

/// `Claude Code, asked your prompt`, or for several, each with the end
/// with the end of its branch: `Claude Code (-claude), Codex (-codex)`.
fn asked_line(kinds: &[monarch_core::AgentId]) -> String {
    if let [kind] = kinds {
        return format!("{}, asked your prompt", kind.display_name());
    }
    let names: Vec<String> = kinds
        .iter()
        .map(|k| format!("{} (-{k})", k.display_name()))
        .collect();
    names.join(", ")
}

fn inner(popup: Rect) -> Rect {
    PopupFrame::inner(popup)
}

#[cfg(test)]
mod tests {
    use monarch_core::AgentId;

    use crate::OverlayKey;

    use super::*;

    fn draw(form: &WorktreeForm, width: u16) -> String {
        let area = Rect::new(0, 0, width, 8);
        let mut buf = Buffer::empty(area);
        WorktreeFormView { form, theme: None }.render(area, &mut buf);
        (0..area.height)
            .map(|y| {
                (0..area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn branch_choices_and_errors() {
        let mut form = WorktreeForm::new("/r");
        for c in "feat/x".chars() {
            form.key(OverlayKey::Char(c));
        }
        form.key(OverlayKey::Tab);
        form.key(OverlayKey::Enter);
        form.failed("/Users/someone/Projects/repos/app-worktrees/feat-x already exists");
        insta::assert_snapshot!(draw(&form, 64), @"
        ╭ new worktree ────────────────────────────────────────────╮
        │ branch  feat/x                                           │
        │ start   shell   claude   codex   gemini   opencode       │
        │ /Users/someone/Projects/repos/app-worktrees/feat-x       │
        │ already exists                                           │
        ╰ tab choose · enter create · esc cancel ──────────────────╯
        ");
        let view = WorktreeFormView {
            form: &form,
            theme: None,
        };
        assert_eq!(view.cursor(Rect::new(0, 0, 64, 6)), Position::new(18, 1));
    }

    #[test]
    fn choices_scroll_to_keep_the_chosen_one_in_view() {
        let mut form = WorktreeForm::new("/r");
        let start_row = |form: &WorktreeForm| {
            draw(form, 64)
                .lines()
                .find(|l| l.contains("start"))
                .unwrap_or_default()
                .to_owned()
        };
        assert!(start_row(&form).contains(" shell "));
        for _ in 1..worktree_choices().len() {
            form.key(OverlayKey::Tab);
        }
        let row = start_row(&form);
        assert!(row.contains(" amp "), "the last choice shows: {row}");
        assert!(!row.contains(" shell "), "scrolled past the first: {row}");
    }

    #[test]
    fn an_ask_shows_its_agents_instead_of_the_choices() {
        let one = WorktreeForm::for_ask("/r", vec![AgentId::new("claude")], "x".into(), "why slow");
        insta::assert_snapshot!(draw(&one, 64), @"
        ╭ new worktree ────────────────────────────────────────────╮
        │ branch  ask/why-slow                                     │
        │ start   Claude Code, asked your prompt                   │
        ╰ enter create · esc cancel ───────────────────────────────╯
        ");
        let both = WorktreeForm::for_ask(
            "/r",
            vec![AgentId::new("claude"), AgentId::new("codex")],
            "x".into(),
            "why slow",
        );
        insta::assert_snapshot!(draw(&both, 64), @"
        ╭ new worktree for each agent ─────────────────────────────╮
        │ branch  ask/why-slow                                     │
        │ start   Claude Code (-claude), Codex (-codex)            │
        ╰ enter create · esc cancel ───────────────────────────────╯
        ");
    }

    #[test]
    fn a_fresh_form_has_no_message_row() {
        let form = WorktreeForm::new("/r");
        let view = WorktreeFormView {
            form: &form,
            theme: None,
        };
        assert_eq!(view.placement(Rect::new(0, 0, 80, 24)).height, CHROME);
    }

    #[test]
    fn too_small_draws_nothing() {
        let form = WorktreeForm::new("/r");
        assert_eq!(draw(&form, 12).trim(), "");
    }
}
