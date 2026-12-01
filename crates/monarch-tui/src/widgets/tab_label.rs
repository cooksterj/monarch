//! One tab as the status line shows it.

use super::GlyphLook;

/// A tab's label (`1 vim`) and, when one of its panes needs the user, the
/// glyph of the most urgent such state, drawn before the label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabLabel {
    /// Its number and name.
    pub text: String,
    /// The glyph marking it as needing the user, if any pane does.
    pub mark: Option<GlyphLook>,
}

impl TabLabel {
    /// A tab with nothing waiting in it.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            mark: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_start_unmarked() {
        let tab = TabLabel::new("1 vim");
        assert_eq!((tab.text.as_str(), tab.mark), ("1 vim", None));
        let marked = TabLabel {
            mark: Some(GlyphLook::plain('◆')),
            ..tab.clone()
        };
        assert_ne!(tab, marked);
    }
}
