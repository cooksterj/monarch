//! `monarch doctor`'s report: a header, the findings by section with
//! each agent's icon, and a tally.

use std::io::{self, Write};

use super::{Finding, Section, Status};
use crate::paint::Painter;

/// The summary's rule, in cells.
const RULE: usize = 44;

/// Writes findings the way [`Painter`] styles them.
pub(crate) struct DoctorReport<'a> {
    painter: &'a Painter,
    /// The widest topic, so every section's text lines up.
    width: usize,
}

impl<'a> DoctorReport<'a> {
    /// A report of `findings`, styled by `painter`.
    pub fn new(painter: &'a Painter, findings: &[Finding]) -> Self {
        let width = findings.iter().map(|f| f.topic.chars().count()).max();
        Self {
            painter,
            width: width.unwrap_or(0),
        }
    }

    /// Writes the whole report.
    ///
    /// # Errors
    /// `out` can't be written.
    pub fn write(&self, findings: &[Finding], out: &mut dyn Write) -> io::Result<()> {
        writeln!(out, "{}\n", self.painter.header("doctor"))?;
        for section in Section::ALL {
            let rows: Vec<_> = findings.iter().filter(|f| f.section == section).collect();
            if rows.is_empty() {
                continue;
            }
            writeln!(out, "{}", self.painter.heading(section.title()))?;
            for finding in rows {
                self.row(finding, out)?;
            }
            writeln!(out)?;
        }
        writeln!(out, "{}", self.painter.rule(RULE))?;
        writeln!(out, "  {}", self.tally(findings))
    }

    /// Only what needs attention, then a one-line verdict on all of
    /// `findings`: for after `monarch setup`, whose report already shows
    /// each agent.
    ///
    /// # Errors
    /// `out` can't be written.
    pub fn write_quiet(&self, findings: &[Finding], out: &mut dyn Write) -> io::Result<()> {
        writeln!(out)?;
        let attention = findings.iter().filter(|f| f.status >= Status::Warn);
        for finding in attention {
            self.row(finding, out)?;
        }
        writeln!(out, "  {}", self.verdict(findings))
    }

    /// `✓ doctor: everything is in place`, or what needs fixing.
    fn verdict(&self, findings: &[Finding]) -> String {
        let count = |s: Status| findings.iter().filter(|f| f.status == s).count();
        let (failed, warned) = (count(Status::Fail), count(Status::Warn));
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let (worst, text) = match (failed, warned) {
            (0, 0) => (Status::Ok, "doctor: everything is in place".to_owned()),
            (0, w) => (
                Status::Warn,
                format!("doctor: {}; the rest is in place", plural(w, "warning")),
            ),
            (f, 0) => (Status::Fail, format!("doctor: {f} to fix")),
            (f, w) => (
                Status::Fail,
                format!("doctor: {f} to fix, {}", plural(w, "warning")),
            ),
        };
        let hint = self.painter.dim("(`monarch doctor` for the full report)");
        format!("{} {text}  {hint}", self.mark(worst))
    }

    /// One finding, and its fix below it when there is something to fix.
    fn row(&self, f: &Finding, out: &mut dyn Write) -> io::Result<()> {
        let p = self.painter;
        let topic = format!("{:width$}", f.topic, width = self.width);
        let mark = self.mark(f.status);
        let text = p.paths(&f.text);
        let text = if f.status == Status::Note {
            p.dim(&text)
        } else {
            text
        };
        let indent = match f.agent.as_ref().map(|a| p.agent_icon(a)) {
            Some(icon) => {
                writeln!(out, "    {icon} {}  {mark} {text}", p.bold(&topic, None))?;
                self.width + 10
            }
            None => {
                writeln!(out, "    {mark} {topic}  {text}")?;
                self.width + 8
            }
        };
        if let Some(fix) = f.fix.as_ref().filter(|_| f.status != Status::Ok) {
            let arrow = p.fg("→", p.theme().accent);
            writeln!(out, "{:indent$}{arrow} {}", "", p.paths(fix))?;
        }
        Ok(())
    }

    fn mark(&self, status: Status) -> String {
        match status.colour(self.painter.theme()) {
            Some(colour) => self.painter.bold(status.mark(), Some(colour)),
            None => self.painter.dim(status.mark()),
        }
    }

    /// `✗ 1 to fix   ! 2 warnings   ✓ 9 ok`, or all clear.
    fn tally(&self, findings: &[Finding]) -> String {
        let count = |s: Status| findings.iter().filter(|f| f.status == s).count();
        let (failed, warned, ok) = (count(Status::Fail), count(Status::Warn), count(Status::Ok));
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let part = |status: Status, text: String| format!("{} {text}", self.mark(status));
        if failed + warned == 0 {
            return part(
                Status::Ok,
                "Everything Monarch needs is in place.".to_owned(),
            );
        }
        let mut parts = Vec::new();
        if failed > 0 {
            parts.push(part(Status::Fail, format!("{failed} to fix")));
        }
        if warned > 0 {
            parts.push(part(Status::Warn, plural(warned, "warning")));
        }
        parts.push(part(Status::Ok, format!("{ok} ok")));
        parts.join("   ")
    }
}

#[cfg(test)]
mod tests {
    use monarch_core::AgentId;

    use super::*;

    fn report(findings: &[Finding]) -> String {
        let painter = Painter::plain();
        let mut out = Vec::new();
        DoctorReport::new(&painter, findings)
            .write(findings, &mut out)
            .expect("writes");
        String::from_utf8(out).expect("utf8")
    }

    #[test]
    fn findings_are_grouped_with_agent_icons_and_a_tally() {
        let text = report(&[
            Finding::new(Status::Ok, "git", "2.50").within(Section::Environment),
            Finding::new(Status::Fail, "Codex", "3 hooks missing")
                .fix("monarch setup")
                .within(Section::Agents)
                .about(AgentId::new("codex")),
            Finding::new(Status::Ok, "config", "fine").fix("never shown"),
        ]);
        let body: Vec<&str> = text.lines().skip(2).collect();
        assert_eq!(
            body,
            [
                "  Monarch",
                "    ✓ config  fine",
                "",
                "  Agents",
                &format!(
                    "    {} Codex   ✗ 3 hooks missing",
                    AgentId::new("codex").icon()
                ),
                "                → monarch setup",
                "",
                "  Environment",
                "    ✓ git     2.50",
                "",
                &format!("  {}", "─".repeat(RULE)),
                "  ✗ 1 to fix   ✓ 2 ok",
            ]
        );
        assert!(text.starts_with("  🦋 monarch doctor"), "{text}");
    }

    #[test]
    fn quiet_shows_only_what_needs_attention() {
        let findings = [
            Finding::new(Status::Ok, "git", "2.50"),
            Finding::new(Status::Note, "sessions", "none"),
            Finding::new(Status::Warn, "monarch", "not on PATH").fix("add it"),
        ];
        let painter = Painter::plain();
        let shown = [findings[2].clone()];
        let mut out = Vec::new();
        DoctorReport::new(&painter, &shown)
            .write_quiet(&findings, &mut out)
            .expect("writes");
        let text = String::from_utf8(out).expect("utf8");
        assert_eq!(
            text,
            "\n    ! monarch  not on PATH\n\
             \x20              → add it\n\
             \x20 ! doctor: 1 warning; the rest is in place  (`monarch doctor` for the full report)\n"
        );
        let mut out = Vec::new();
        DoctorReport::new(&painter, &[])
            .write_quiet(&findings[..2], &mut out)
            .expect("writes");
        let clear = String::from_utf8(out).expect("utf8");
        assert!(
            clear.starts_with("\n  ✓ doctor: everything is in place"),
            "{clear}"
        );
    }

    #[test]
    fn all_clear_says_so() {
        let text = report(&[Finding::new(Status::Note, "sessions", "none")]);
        assert!(
            text.ends_with("  ✓ Everything Monarch needs is in place.\n"),
            "{text}"
        );
        assert!(
            !text.contains("Agents"),
            "empty sections are left out: {text}"
        );
    }
}
