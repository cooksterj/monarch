//! `monarch setup`'s report: a header, a block per agent (its icon, its
//! file, a coloured line per kind of change) and a tally.

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::Path;

use crate::HookCommand;
use crate::paint::Painter;
use crate::setup::{Change, ChangeKind};

/// Where an agent's change lines start.
const INDENT: &str = "      ";
/// Event lists wrap at this many characters.
const WRAP: usize = 60;
/// The summary's rule, in cells.
const RULE: usize = 44;

/// Writes setup's report as it goes, and counts how each agent fared.
pub(crate) struct SetupReport<'a> {
    painter: &'a Painter,
    out: &'a mut dyn Write,
    dry_run: bool,
    uninstall: bool,
    done: usize,
    absent: usize,
    failed: usize,
    /// Whether anything was (or would be) changed.
    edited: bool,
}

impl<'a> SetupReport<'a> {
    /// A report to `out`, styled by `painter`, of a run with these flags.
    pub fn new(painter: &'a Painter, out: &'a mut dyn Write, args: crate::SetupArgs) -> Self {
        Self {
            painter,
            out,
            dry_run: args.dry_run,
            uninstall: args.uninstall,
            done: 0,
            absent: 0,
            failed: 0,
            edited: false,
        }
    }

    /// The header, and a note when nothing will be written.
    pub fn start(&mut self) -> io::Result<()> {
        writeln!(self.out, "{}", self.painter.header("setup"))?;
        if self.dry_run {
            let note = self.painter.dim("Dry run: nothing is written.");
            writeln!(self.out, "  {note}")?;
        }
        writeln!(self.out)
    }

    /// `agent`'s heading: its icon, name and settings file.
    pub fn agent(&mut self, agent: HookCommand, path: &Path) -> io::Result<()> {
        self.done += 1;
        let path = self
            .painter
            .dim(&self.painter.paths(&path.display().to_string()));
        writeln!(self.out, "{}  {path}", self.title(agent))
    }

    /// `agent` isn't installed: `dir` doesn't exist.
    pub fn absent(&mut self, agent: HookCommand, dir: &Path) -> io::Result<()> {
        self.absent += 1;
        let dir = self.painter.paths(&dir.display().to_string());
        let text = self
            .painter
            .dim(&format!("not installed ({dir} not found)"));
        writeln!(self.out, "{}  {text}", self.title(agent))
    }

    /// Setting up the agent last headed failed with `error`.
    pub fn failed(&mut self, error: &str) -> io::Result<()> {
        self.failed += 1;
        self.done = self.done.saturating_sub(1);
        let mark = self.painter.bold("✗", Some(self.painter.theme().error));
        writeln!(self.out, "{INDENT}{mark} {}", self.painter.paths(error))
    }

    /// One line per kind of change to the hooks, naming their events.
    pub fn changes(&mut self, changes: &[Change]) -> io::Result<()> {
        if changes.is_empty() {
            return writeln!(
                self.out,
                "{INDENT}{}",
                self.painter.dim("· no Monarch hooks")
            );
        }
        let mut by_kind: BTreeMap<ChangeKind, Vec<&str>> = BTreeMap::new();
        for change in changes {
            by_kind.entry(change.kind).or_default().push(&change.event);
        }
        for (kind, events) in by_kind {
            let count = events.len();
            let what = format!("{count} hook{}", if count == 1 { "" } else { "s" });
            self.line(kind, &what)?;
            if !kind.edits() && kind != ChangeKind::Skipped {
                continue;
            }
            self.edited = true;
            for line in wrap(&events) {
                writeln!(self.out, "{INDENT}    {}", self.painter.dim(&line))?;
            }
        }
        Ok(())
    }

    /// The file Monarch owns at `path` (`what`: its skill, its plugin)
    /// met `kind`.
    pub fn owned(&mut self, kind: ChangeKind, what: &str, path: &Path) -> io::Result<()> {
        self.edited |= kind.edits();
        let path = self.painter.paths(&path.display().to_string());
        self.line(kind, &format!("{what} {}", self.painter.dim(&path)))
    }

    /// The old file was saved at `path`.
    pub fn backup(&mut self, path: &Path) -> io::Result<()> {
        let path = self.painter.paths(&path.display().to_string());
        let text = self.painter.dim(&format!("backup {path}"));
        writeln!(self.out, "{INDENT}  {text}")
    }

    /// A heading for one of Monarch's own settings, kept in `path`.
    pub fn section(&mut self, title: &str, path: &Path) -> io::Result<()> {
        let path = self
            .painter
            .dim(&self.painter.paths(&path.display().to_string()));
        writeln!(self.out, "\n{}  {path}", self.painter.heading(title))
    }

    /// A plain line under the current heading.
    pub fn text(&mut self, text: &str) -> io::Result<()> {
        writeln!(self.out, "{INDENT}{}", self.painter.dim(text))
    }

    /// One of Monarch's own settings met `kind`.
    pub fn setting(&mut self, kind: ChangeKind, what: &str) -> io::Result<()> {
        self.edited |= kind.edits();
        self.line(kind, what)
    }

    /// Asks `question` and reads the answer's line from `input`.
    pub fn ask(&mut self, question: &str, input: &mut dyn BufRead) -> io::Result<String> {
        let mark = self.painter.fg("?", self.painter.theme().accent);
        write!(self.out, "{INDENT}{mark} {question}: ")?;
        self.out.flush()?;
        let mut answer = String::new();
        input.read_line(&mut answer)?;
        Ok(answer)
    }

    /// Something the user does next.
    pub fn note(&mut self, text: &str) -> io::Result<()> {
        let arrow = self.painter.fg("→", self.painter.theme().accent);
        writeln!(self.out, "{INDENT}{arrow} {text}")
    }

    /// The rule and tally; whether every agent went well.
    pub fn finish(&mut self) -> io::Result<bool> {
        let p = self.painter;
        let ok = p.bold("✓", Some(p.theme().done_to));
        let verb = match (self.dry_run, self.uninstall, self.edited) {
            (true, _, _) => "checked",
            (false, _, false) => "up to date",
            (false, false, true) => "set up",
            (false, true, true) => "cleaned up",
        };
        let mut parts = vec![format!("{ok} {} {verb}", agents(self.done))];
        if self.absent > 0 {
            parts.push(format!("{} {} not installed", p.dim("·"), self.absent));
        }
        if self.failed > 0 {
            let fail = p.bold("✗", Some(p.theme().error));
            parts.push(format!("{fail} {} failed", self.failed));
        }
        writeln!(self.out, "\n{}", p.rule(RULE))?;
        writeln!(self.out, "  {}", parts.join("   "))?;
        Ok(self.failed == 0)
    }

    fn title(&self, agent: HookCommand) -> String {
        let icon = self.painter.agent_icon(&agent.agent());
        let width = HookCommand::ALL
            .iter()
            .map(|a| a.title().chars().count())
            .max();
        let title = format!("{:width$}", agent.title(), width = width.unwrap_or(0));
        format!("  {icon} {}", self.painter.bold(&title, None))
    }

    fn line(&mut self, kind: ChangeKind, what: &str) -> io::Result<()> {
        let mark = match kind.colour(self.painter.theme()) {
            Some(colour) => self.painter.bold(kind.mark(), Some(colour)),
            None => self.painter.dim(kind.mark()),
        };
        let verb = format!("{:<12}", kind.verb(self.dry_run));
        writeln!(self.out, "{INDENT}{mark} {verb} {what}")
    }
}

fn agents(n: usize) -> String {
    format!("{n} agent{}", if n == 1 { "" } else { "s" })
}

/// `events` as comma-separated lines of at most [`WRAP`] characters.
fn wrap(events: &[&str]) -> Vec<String> {
    let mut lines = vec![String::new()];
    for (i, event) in events.iter().enumerate() {
        let piece = if i + 1 < events.len() {
            format!("{event}, ")
        } else {
            (*event).to_owned()
        };
        let last = lines.last_mut().expect("invariant: lines starts non-empty");
        if !last.is_empty() && last.len() + piece.trim_end().len() > WRAP {
            lines.push(String::new());
        }
        lines
            .last_mut()
            .expect("invariant: just pushed")
            .push_str(&piece);
    }
    lines.into_iter().map(|l| l.trim_end().to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(f: impl FnOnce(&mut SetupReport<'_>) -> io::Result<()>) -> String {
        let painter = Painter::plain();
        let mut out = Vec::new();
        let mut report = SetupReport::new(&painter, &mut out, crate::SetupArgs::default());
        f(&mut report).expect("writes");
        String::from_utf8(out).expect("utf8")
    }

    #[test]
    fn changes_are_counted_marked_and_their_events_wrapped() {
        let events = [
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "Stop",
        ];
        let changes: Vec<Change> = events
            .iter()
            .map(|e| Change::new(*e, ChangeKind::Added))
            .collect();
        let text = written(|r| r.changes(&changes));
        assert_eq!(
            text,
            "      + added        5 hooks\n\
             \x20         SessionStart, UserPromptSubmit, PreToolUse, PostToolUse,\n\
             \x20         Stop\n"
        );
        assert_eq!(written(|r| r.changes(&[])), "      · no Monarch hooks\n");
        let same = [Change::new("Stop", ChangeKind::Unchanged)];
        assert_eq!(
            written(|r| r.changes(&same)),
            "      = unchanged    1 hook\n",
            "no list"
        );
    }

    #[test]
    fn the_tally_counts_each_agent_once() {
        let text = written(|r| {
            r.agent(HookCommand::Claude, Path::new("/x/settings.json"))?;
            r.absent(HookCommand::Codex, Path::new("/x/.codex"))?;
            r.agent(HookCommand::Gemini, Path::new("/x/g.json"))?;
            r.failed("not valid JSON")?;
            assert!(!r.finish()?, "a failure fails the run");
            Ok(())
        });
        assert!(
            text.contains("Codex           not installed (/x/.codex not found)"),
            "{text}"
        );
        assert!(
            text.ends_with("  ✓ 1 agent up to date   · 1 not installed   ✗ 1 failed\n"),
            "{text}"
        );
    }
}
