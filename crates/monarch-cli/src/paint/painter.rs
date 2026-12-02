//! Styles report text in the theme's colours at the terminal's depth.

use monarch_core::{AgentId, AgentRegistry, Rgb, Theme};

use super::{ColourDepth, HomePath};

/// The butterfly every report opens with.
const GLYPH: &str = "🦋";

/// Turns text into styled text; plain when the depth is
/// [`ColourDepth::None`]. Pad text before painting it: escapes have no
/// width but count as characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Painter {
    depth: ColourDepth,
    theme: Theme,
    home: HomePath,
}

impl Painter {
    /// A painter for `theme` at `depth`, abbreviating paths under `home`.
    pub fn new(depth: ColourDepth, theme: Theme, home: HomePath) -> Self {
        Self { depth, theme, home }
    }

    /// A painter for standard output: its colour depth and `HOME`.
    pub fn for_stdout(theme: Theme) -> Self {
        Self::new(ColourDepth::for_stdout(), theme, HomePath::from_env())
    }

    /// A painter that leaves text as it is.
    #[cfg(test)]
    pub fn plain() -> Self {
        Self::new(ColourDepth::None, Theme::dark(), HomePath::default())
    }

    /// `text` with paths under home written `~/…`.
    pub fn paths(&self, text: &str) -> String {
        self.home.shorten(text)
    }

    /// The colours it paints with.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// `text` in `rgb`.
    pub fn fg(&self, text: &str, rgb: Rgb) -> String {
        self.sgr(text, self.depth.foreground(rgb))
    }

    /// `text` in bold, in `rgb` if given.
    pub fn bold(&self, text: &str, rgb: Option<Rgb>) -> String {
        let colour = rgb.and_then(|c| self.depth.foreground(c));
        let params = colour.map_or_else(|| "1".to_owned(), |c| format!("1;{c}"));
        self.sgr(text, Some(params))
    }

    /// `text` faint: paths, event lists and other detail.
    pub fn dim(&self, text: &str) -> String {
        self.sgr(text, Some("2".to_owned()))
    }

    /// The report's first line: `🦋 monarch <command>  v<version>`.
    pub fn header(&self, command: &str) -> String {
        let name = self.bold("monarch", Some(self.theme.wing));
        let version = self.dim(concat!("v", env!("CARGO_PKG_VERSION")));
        format!("  {GLYPH} {name} {}  {version}", self.bold(command, None))
    }

    /// `agent`'s icon in its colour: the config's, else its theme token's.
    pub fn agent_icon(&self, agent: &AgentId) -> String {
        let registry = AgentRegistry::current();
        let colour = registry.get(agent).and_then(|d| d.color);
        let colour = colour.or_else(|| self.theme.agent(agent));
        let icon = agent.icon().to_string();
        colour.map_or_else(|| icon.clone(), |c| self.fg(&icon, c))
    }

    /// A section's heading.
    pub fn heading(&self, text: &str) -> String {
        format!("  {}", self.bold(text, Some(self.theme.accent)))
    }

    /// A faint line `width` cells long, above a report's summary.
    pub fn rule(&self, width: usize) -> String {
        format!("  {}", self.dim(&"─".repeat(width)))
    }

    fn sgr(&self, text: &str, params: Option<String>) -> String {
        match params {
            Some(p) if self.depth != ColourDepth::None && !text.is_empty() => {
                format!("\x1b[{p}m{text}\x1b[0m")
            }
            _ => text.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_painters_change_nothing() {
        let plain = Painter::plain();
        assert_eq!(plain.fg("ok", Rgb::hex(0x00ff00)), "ok");
        assert_eq!(plain.bold("Agents", None), "Agents");
        assert_eq!(plain.dim("~/x"), "~/x");
        assert_eq!(plain.rule(3), "  ───");
        let codex = AgentId::new("codex");
        assert_eq!(plain.agent_icon(&codex), codex.icon().to_string());
        let header = plain.header("doctor");
        assert!(header.starts_with("  🦋 monarch doctor  v"), "{header}");
    }

    #[test]
    fn colour_painters_wrap_text_in_escapes() {
        let true_colour = Painter::new(ColourDepth::True, Theme::dark(), HomePath::new("/h"));
        assert_eq!(true_colour.paths("/h/.claude"), "~/.claude");
        let red = Rgb::hex(0xff0000);
        assert_eq!(true_colour.fg("✗", red), "\x1b[38;2;255;0;0m✗\x1b[0m");
        assert_eq!(
            true_colour.bold("x", Some(red)),
            "\x1b[1;38;2;255;0;0mx\x1b[0m"
        );
        assert_eq!(true_colour.dim("p"), "\x1b[2mp\x1b[0m");
        assert_eq!(true_colour.dim(""), "", "nothing to style");
        let unknown = AgentId::new("zzz-unknown");
        assert_eq!(
            true_colour.agent_icon(&unknown),
            unknown.icon().to_string(),
            "no colour known"
        );
        assert_eq!(true_colour.theme(), &Theme::dark());
    }
}
