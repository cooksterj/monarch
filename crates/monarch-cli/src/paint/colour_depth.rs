//! How many colours the report's terminal shows, and a colour as the
//! escape that sets it.

use monarch_core::Rgb;

use super::TerminalTraits;

/// The colours a report may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColourDepth {
    /// Plain text: piped, `NO_COLOR`, or `TERM=dumb`.
    None,
    /// The xterm 256-colour palette.
    Ansi256,
    /// 24-bit colour (`COLORTERM=truecolor`).
    True,
}

impl ColourDepth {
    /// The depth for a terminal with these traits. `NO_COLOR` set to
    /// anything but the empty string turns colour off (no-color.org).
    pub fn detect(traits: TerminalTraits<'_>) -> Self {
        let no_color = traits.no_color.is_some_and(|v| !v.is_empty());
        if !traits.tty || no_color || traits.term == Some("dumb") {
            return Self::None;
        }
        match traits.colorterm {
            Some("truecolor" | "24bit") => Self::True,
            _ => Self::Ansi256,
        }
    }

    /// The depth for standard output, from the environment.
    pub fn for_stdout() -> Self {
        use std::io::IsTerminal;
        let var = |name| std::env::var(name).ok();
        let (no_color, colorterm, term) = (var("NO_COLOR"), var("COLORTERM"), var("TERM"));
        Self::detect(TerminalTraits {
            tty: std::io::stdout().is_terminal(),
            no_color: no_color.as_deref(),
            colorterm: colorterm.as_deref(),
            term: term.as_deref(),
        })
    }

    /// The SGR parameters that make text `rgb`; `None` without colour.
    pub fn foreground(self, rgb: Rgb) -> Option<String> {
        match self {
            Self::None => None,
            Self::True => Some(format!("38;2;{};{};{}", rgb.r, rgb.g, rgb.b)),
            Self::Ansi256 => Some(format!("38;5;{}", nearest_256(rgb))),
        }
    }
}

/// The closest colour in the 6×6×6 cube or the grey ramp.
fn nearest_256(rgb: Rgb) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let step = |c: u8| {
        let near = LEVELS.iter().enumerate().min_by_key(|(_, l)| l.abs_diff(c));
        near.map_or(0, |(i, _)| u8::try_from(i).unwrap_or(0))
    };
    let (r, g, b) = (step(rgb.r), step(rgb.g), step(rgb.b));
    let cube = 16 + 36 * r + 6 * g + b;
    let cube_rgb = [LEVELS[r as usize], LEVELS[g as usize], LEVELS[b as usize]];
    let mean = (u16::from(rgb.r) + u16::from(rgb.g) + u16::from(rgb.b)) / 3;
    let grey_index = u8::try_from(mean.saturating_sub(3) / 10)
        .unwrap_or(23)
        .min(23);
    let grey = 8 + 10 * u16::from(grey_index);
    let distance = |c: [u16; 3]| {
        let d = |a: u8, b: u16| (i32::from(a) - i32::from(b)).pow(2);
        d(rgb.r, c[0]) + d(rgb.g, c[1]) + d(rgb.b, c[2])
    };
    if distance([grey; 3]) < distance(cube_rgb.map(u16::from)) {
        232 + grey_index
    } else {
        cube
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn traits(tty: bool, colorterm: Option<&str>) -> TerminalTraits<'_> {
        TerminalTraits {
            tty,
            colorterm,
            term: Some("xterm-256color"),
            no_color: None,
        }
    }

    #[test]
    fn colour_only_on_a_terminal_that_wants_it() {
        assert_eq!(
            ColourDepth::detect(traits(true, Some("truecolor"))),
            ColourDepth::True
        );
        assert_eq!(
            ColourDepth::detect(traits(true, None)),
            ColourDepth::Ansi256
        );
        assert_eq!(
            ColourDepth::detect(traits(false, Some("truecolor"))),
            ColourDepth::None,
            "piped"
        );
        let no_color = TerminalTraits {
            no_color: Some("1"),
            ..traits(true, None)
        };
        assert_eq!(ColourDepth::detect(no_color), ColourDepth::None);
        let empty = TerminalTraits {
            no_color: Some(""),
            ..traits(true, None)
        };
        assert_eq!(
            ColourDepth::detect(empty),
            ColourDepth::Ansi256,
            "empty NO_COLOR is unset"
        );
        let dumb = TerminalTraits {
            term: Some("dumb"),
            ..traits(true, None)
        };
        assert_eq!(ColourDepth::detect(dumb), ColourDepth::None);
    }

    #[test]
    fn colours_become_escapes_for_each_depth() {
        let orange = Rgb::hex(0xe8761b);
        assert_eq!(
            ColourDepth::True.foreground(orange).as_deref(),
            Some("38;2;232;118;27")
        );
        assert_eq!(
            ColourDepth::Ansi256.foreground(orange).as_deref(),
            Some("38;5;172")
        );
        assert_eq!(ColourDepth::None.foreground(orange), None);
        assert_eq!(nearest_256(Rgb::hex(0x808080)), 244, "greys use the ramp");
        assert_eq!(nearest_256(Rgb::hex(0xff0000)), 196);
    }
}
