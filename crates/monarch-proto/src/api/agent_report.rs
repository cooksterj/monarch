//! `agent.report`: what an agent's hook says it is doing.

use monarch_core::{AgentId, AgentState, PaneId};
use serde::{Deserialize, Serialize};

use crate::{BackgroundTask, SubagentReport};

/// Sent by `monarch hook <agent>`. Hooks are the authoritative signal: a
/// reported state replaces whatever was guessed.
///
/// A hook that runs inside its pane names it (`MONARCH_PANE`). Codex runs
/// hooks in a shared background process whose environment belongs to
/// whichever pane started it, so its reports name no pane; the server
/// finds it from `session_id` (once seen) or `cwd` (a pane running that
/// agent there).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentReport {
    /// The pane the agent runs in, when the hook knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<PaneId>,
    /// Which agent reports.
    pub agent: AgentId,
    /// Its new state; `None` leaves the state as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<AgentState>,
    /// A new activity line; `None` keeps the current one, an empty string
    /// clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    /// The agent's own session id, for resuming it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// The agent's working directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The sub-agent the event came from; `state` and `activity` are
    /// still the parent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent: Option<SubagentReport>,
    /// At the end of a turn, the agent's background tasks still in
    /// flight; `None` when the hook doesn't say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Vec<BackgroundTask>>,
    /// The user sent a new prompt (not the agent waking itself with a
    /// background task's result): the last turn's finished sub-agents go.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub user_prompt: bool,
}

impl AgentReport {
    /// The API method name.
    pub const METHOD: &'static str = "agent.report";

    /// Most bytes of text an activity carries: a prompt or an agent's
    /// whole last message, as `agent.read` gives it, up to this. Keeps
    /// every report well inside the server's request limit.
    pub const MAX_TEXT: usize = 64 * 1024;

    /// This report with its own and its sub-agent's activity cut to
    /// [`Self::MAX_TEXT`] bytes, so a pasted log or a long answer still
    /// reaches the server.
    #[must_use]
    pub fn clipped(mut self) -> Self {
        let sub = self.subagent.as_mut().and_then(|s| s.activity.as_mut());
        for text in self.activity.iter_mut().chain(sub) {
            Self::clip_text(text, Self::MAX_TEXT);
        }
        self
    }

    /// Cuts `text` to at most `max` bytes, on a character boundary.
    pub fn clip_text(text: &mut String, max: usize) {
        if text.len() > max {
            let cut = (0..=max).rev().find(|i| text.is_char_boundary(*i));
            text.truncate(cut.unwrap_or(0));
        }
    }

    /// A report from `agent` in `pane` that changes nothing yet.
    #[must_use]
    pub fn new(pane: PaneId, agent: AgentId) -> Self {
        Self {
            pane: Some(pane),
            ..Self::unplaced(agent)
        }
    }

    /// A report from `agent` that does not know its pane.
    #[must_use]
    pub fn unplaced(agent: AgentId) -> Self {
        Self {
            pane: None,
            agent,
            state: None,
            activity: None,
            session_id: None,
            cwd: None,
            subagent: None,
            background: None,
            user_prompt: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_clipped_on_a_character_boundary() {
        let long = "é".repeat(AgentReport::MAX_TEXT);
        let report = AgentReport {
            activity: Some(long.clone()),
            subagent: Some(crate::SubagentReport {
                id: "a1".into(),
                kind: None,
                label: None,
                state: None,
                activity: Some(long),
            }),
            ..AgentReport::new(PaneId(1), AgentId::new("claude"))
        }
        .clipped();
        let text = report.activity.expect("kept");
        assert_eq!(
            text.len(),
            AgentReport::MAX_TEXT,
            "two-byte characters fill it"
        );
        let sub = report.subagent.and_then(|s| s.activity).expect("sub kept");
        assert_eq!(sub, text);
        let mut short = String::from("ok");
        AgentReport::clip_text(&mut short, 1);
        assert_eq!(short, "o");
        let mut odd = String::from("é");
        AgentReport::clip_text(&mut odd, 1);
        assert_eq!(odd, "", "never half a character");
    }

    #[test]
    fn only_set_fields_are_sent() {
        let report = AgentReport {
            state: Some(AgentState::Blocked),
            ..AgentReport::new(PaneId(2), AgentId::new("claude"))
        };
        let json = serde_json::to_string(&report).expect("json");
        assert_eq!(json, r#"{"pane":2,"agent":"claude","state":"blocked"}"#);
        let back: AgentReport = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, report);
    }

    #[test]
    fn reports_without_a_pane_carry_where_the_agent_works() {
        let report = AgentReport {
            cwd: Some("/w".into()),
            ..AgentReport::unplaced(AgentId::new("codex"))
        };
        let json = serde_json::to_string(&report).expect("json");
        assert_eq!(json, r#"{"agent":"codex","cwd":"/w"}"#);
        assert_eq!(
            serde_json::from_str::<AgentReport>(&json).ok(),
            Some(report)
        );
    }

    #[test]
    fn any_agent_id_is_carried() {
        let line = r#"{"pane":2,"agent":"gemini"}"#;
        let report: AgentReport = serde_json::from_str(line).expect("any id");
        assert_eq!(report.agent, AgentId::new("gemini"));
        assert!(
            serde_json::from_str::<AgentReport>(r#"{"pane":2}"#).is_err(),
            "one is needed"
        );
    }
}
