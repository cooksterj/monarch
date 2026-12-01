//! What a key did in the launch picker.

use monarch_core::AgentId;

/// The result of one key in the launch picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchStep {
    /// Still open.
    Open,
    /// Closed without choosing.
    Close,
    /// Close and start this agent in a new tab.
    Launch(AgentId),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launches_carry_their_agent() {
        assert_eq!(
            LaunchStep::Launch(AgentId::new("codex")),
            LaunchStep::Launch(AgentId::new("codex"))
        );
        assert_ne!(
            LaunchStep::Launch(AgentId::new("claude")),
            LaunchStep::Close
        );
    }
}
