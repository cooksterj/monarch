//! Each agent's hook payload in the one format [`super::AgentHook`]
//! reads: Claude Code's (`hook_event_name`, `prompt`, `tool_name`,
//! `tool_input`, `last_assistant_message`, `notification_type`).
//!
//! Claude Code and Codex already send it. Copilot CLI sends it when its
//! events are named in PascalCase, which `monarch setup` does, but also
//! notifies about finished shells and background agents, which aren't the
//! user's business. Gemini CLI has its own event and tool names.

use serde_json::{Map, Value};

use super::opencode_event::opencode_event;
use crate::HookCommand;

/// How one agent's hooks speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HookDialect(pub HookCommand);

/// Gemini CLI's tools by the Claude Code names the activity line knows.
const GEMINI_TOOLS: &[(&str, &str)] = &[
    ("run_shell_command", "Bash"),
    ("write_file", "Write"),
    ("replace", "Edit"),
    ("read_file", "Read"),
    ("read_many_files", "Read"),
    ("glob", "Glob"),
    ("search_file_content", "Grep"),
    ("grep", "Grep"),
    ("web_fetch", "WebFetch"),
    ("google_web_search", "WebSearch"),
];

/// Copilot notifications that wait on the user; the rest (a shell or a
/// background agent finishing) don't.
const COPILOT_ASKS: &[&str] = &["permission_prompt", "elicitation_dialog"];

impl HookDialect {
    /// `input` in the shared format; `None` for an event that means
    /// nothing to Monarch.
    pub fn translate(self, input: Value) -> Option<Value> {
        match self.0 {
            HookCommand::Claude | HookCommand::Codex => Some(input),
            HookCommand::Copilot => copilot(input),
            HookCommand::Gemini => gemini(input),
            HookCommand::OpenCode => opencode_event(&input),
        }
    }

    /// What the hook prints on success. Gemini CLI reads a hook's stderr
    /// when its stdout is empty and shows it, so it gets an empty answer.
    pub fn output(self) -> &'static str {
        match self.0 {
            HookCommand::Gemini => "{}",
            _ => "",
        }
    }
}

fn copilot(mut input: Value) -> Option<Value> {
    let fields = input.as_object_mut()?;
    if field(fields, "hook_event_name") == Some("Notification") {
        let kind = field(fields, "notification_type").unwrap_or_default();
        if !COPILOT_ASKS.contains(&kind) {
            return None;
        }
    }
    // The tutorial shows tool arguments as a JSON string.
    if let Some(Value::String(text)) = fields.get("tool_input")
        && let Ok(parsed) = serde_json::from_str::<Value>(text)
    {
        fields.insert("tool_input".into(), parsed);
    }
    Some(input)
}

fn gemini(mut input: Value) -> Option<Value> {
    let fields = input.as_object_mut()?;
    let event = match field(fields, "hook_event_name")? {
        "BeforeAgent" => "UserPromptSubmit",
        "BeforeTool" => "PreToolUse",
        "AfterTool" => "PostToolUse",
        "PreCompress" => "PreCompact",
        "AfterAgent" => {
            let reply = field(fields, "prompt_response")
                .filter(|r| *r != "[no response text]")
                .map(str::to_owned);
            if let Some(reply) = reply {
                fields.insert("last_assistant_message".into(), reply.into());
            }
            "Stop"
        }
        "Notification" => {
            fields.insert("notification_type".into(), "permission_prompt".into());
            "Notification"
        }
        other @ ("SessionStart" | "SessionEnd") => other,
        _ => return None,
    };
    fields.insert("hook_event_name".into(), event.into());
    let tool = field(fields, "tool_name").and_then(|t| {
        let found = GEMINI_TOOLS.iter().find(|(name, _)| *name == t);
        found.map(|(_, claude)| *claude)
    });
    if let Some(tool) = tool {
        fields.insert("tool_name".into(), tool.into());
    }
    Some(input)
}

fn field<'a>(fields: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    fields.get(key)?.as_str()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn gemini(input: Value) -> Option<Value> {
        HookDialect(HookCommand::Gemini).translate(input)
    }

    fn copilot(input: Value) -> Option<Value> {
        HookDialect(HookCommand::Copilot).translate(input)
    }

    #[test]
    fn gemini_events_and_tools_take_the_shared_names() {
        let prompt = gemini(json!({"hook_event_name": "BeforeAgent", "prompt": "hi"}));
        assert_eq!(prompt.expect("kept")["hook_event_name"], "UserPromptSubmit");
        let tool = gemini(json!({
            "hook_event_name": "BeforeTool", "tool_name": "run_shell_command",
            "tool_input": {"command": "ls"}
        }))
        .expect("kept");
        assert_eq!(
            (&tool["hook_event_name"], &tool["tool_name"]),
            (&json!("PreToolUse"), &json!("Bash"))
        );
        let mcp = gemini(json!({"hook_event_name": "BeforeTool", "tool_name": "mcp_gh_pr"}));
        assert_eq!(
            mcp.expect("kept")["tool_name"],
            "mcp_gh_pr",
            "unknown tools keep their names"
        );
        assert_eq!(
            gemini(json!({"hook_event_name": "AfterModel"})),
            None,
            "per chunk: ignored"
        );
    }

    #[test]
    fn a_gemini_turn_ends_with_its_reply_and_asks_block() {
        let done = gemini(json!({"hook_event_name": "AfterAgent", "prompt_response": "Fixed."}));
        let done = done.expect("kept");
        assert_eq!(
            (&done["hook_event_name"], &done["last_assistant_message"]),
            (&json!("Stop"), &json!("Fixed."))
        );
        let silent = gemini(
            json!({"hook_event_name": "AfterAgent", "prompt_response": "[no response text]"}),
        );
        assert!(
            silent
                .expect("kept")
                .get("last_assistant_message")
                .is_none()
        );
        let ask = gemini(json!({
            "hook_event_name": "Notification", "notification_type": "ToolPermission",
            "message": "Tool Shell requires execution"
        }));
        assert_eq!(ask.expect("kept")["notification_type"], "permission_prompt");
        assert_eq!(HookDialect(HookCommand::Gemini).output(), "{}");
    }

    #[test]
    fn copilot_keeps_only_the_notifications_that_wait_on_the_user() {
        let ask =
            json!({"hook_event_name": "Notification", "notification_type": "permission_prompt"});
        assert_eq!(copilot(ask.clone()), Some(ask));
        let shell =
            json!({"hook_event_name": "Notification", "notification_type": "shell_completed"});
        assert_eq!(copilot(shell), None);
        let stringly = copilot(json!({
            "hook_event_name": "PreToolUse", "tool_name": "Bash",
            "tool_input": "{\"command\": \"git status\"}"
        }));
        assert_eq!(
            stringly.expect("kept")["tool_input"]["command"],
            "git status"
        );
        assert_eq!(HookDialect(HookCommand::Copilot).output(), "");
        let claude = json!({"hook_event_name": "Stop"});
        assert_eq!(
            HookDialect(HookCommand::Claude).translate(claude.clone()),
            Some(claude)
        );
    }
}
