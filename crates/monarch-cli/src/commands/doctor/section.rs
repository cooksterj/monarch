//! The groups `monarch doctor` reports its findings in.

/// A group of findings, in report order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Section {
    /// The binary and its config.
    #[default]
    Monarch,
    /// Each agent's hooks and skill, and which agents are installed.
    Agents,
    /// Git and the terminal.
    Environment,
    /// Running sessions.
    Sessions,
}

impl Section {
    /// Every section, in report order.
    pub const ALL: [Self; 4] = [
        Self::Monarch,
        Self::Agents,
        Self::Environment,
        Self::Sessions,
    ];

    /// Its heading.
    pub fn title(self) -> &'static str {
        match self {
            Self::Monarch => "Monarch",
            Self::Agents => "Agents",
            Self::Environment => "Environment",
            Self::Sessions => "Sessions",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_come_in_report_order_with_titles() {
        assert!(Section::ALL.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(Section::default(), Section::Monarch);
        assert_eq!(Section::Environment.title(), "Environment");
    }
}
