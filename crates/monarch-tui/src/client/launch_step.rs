//! What a key did in the launch picker.

use monarch_core::AgentId;

/// The result of one key in the launch picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchStep {
    /// Still open.
    Open,
    /// Closed without choosing.
    Close,
    /// Close and start this agent in a new tab, with its first prompt
    /// if one was typed.
    Launch(AgentId, Option<String>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launches_carry_their_agent() {
        let codex = |prompt: Option<&str>| {
            LaunchStep::Launch(AgentId::new("codex"), prompt.map(Into::into))
        };
        assert_eq!(codex(None), codex(None));
        assert_ne!(codex(Some("why?")), codex(None), "the prompt counts");
        assert_ne!(codex(None), LaunchStep::Close);
    }
}
