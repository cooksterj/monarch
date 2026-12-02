//! What a terminal says about itself that decides a report's colours.

/// The settings [`ColourDepth::detect`] decides from.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TerminalTraits<'a> {
    /// Whether the output is a terminal.
    pub tty: bool,
    /// `NO_COLOR`, when set.
    pub no_color: Option<&'a str>,
    /// `COLORTERM`.
    pub colorterm: Option<&'a str>,
    /// `TERM`.
    pub term: Option<&'a str>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_known_means_no_terminal() {
        let unknown = TerminalTraits::default();
        assert!(!unknown.tty && unknown.no_color.is_none() && unknown.term.is_none());
    }
}
