//! OpenCode's events, as Monarch's plugin passes them on (`{type, data,
//! cwd, tool, reply}`), in the shared hook format [`super::AgentHook`]
//! reads.

use serde_json::{Map, Value, json};

/// OpenCode's tools by Claude Code's names, and the input field a
/// permission request's resource (a command, a path, a pattern) fills.
const TOOLS: &[(&str, &str, &str)] = &[
    ("shell", "Bash", "command"),
    ("bash", "Bash", "command"),
    ("edit", "Edit", "file_path"),
    ("write", "Write", "file_path"),
    ("read", "Read", "file_path"),
    ("glob", "Glob", "pattern"),
    ("grep", "Grep", "pattern"),
    ("webfetch", "WebFetch", "url"),
    ("websearch", "WebSearch", "query"),
    ("task", "Task", "description"),
];

/// `input` in the shared format; `None` for an event Monarch doesn't use.
pub(crate) fn opencode_event(input: &Value) -> Option<Value> {
    let data = input.get("data")?;
    let mut out = Map::new();
    let event = match input.get("type")?.as_str()? {
        "session.created" => "SessionStart",
        "session.inbox.enqueued" => {
            prompt(&mut out, data)?;
            "UserPromptSubmit"
        }
        "session.execution.started"
        | "session.tool.success"
        | "session.tool.failed"
        | "permission.replied" => "PostToolUse",
        "session.tool.called" => {
            let tool = input.get("tool").and_then(Value::as_str).unwrap_or("tool");
            out.insert("tool_name".into(), claude_name(tool).into());
            copy(&mut out, "tool_input", data.get("input"));
            "PreToolUse"
        }
        "permission.asked" => {
            permission(&mut out, data);
            "PermissionRequest"
        }
        "session.execution.succeeded" => {
            copy(&mut out, "last_assistant_message", input.get("reply"));
            "Stop"
        }
        "session.execution.failed" => {
            copy(&mut out, "error", data.pointer("/error/message"));
            "StopFailure"
        }
        "session.execution.interrupted" => "Interrupt",
        _ => return None,
    };
    out.insert("hook_event_name".into(), event.into());
    copy(&mut out, "session_id", data.get("sessionID"));
    copy(&mut out, "cwd", input.get("cwd"));
    Some(Value::Object(out))
}

/// The user's prompt from a queued inbox item; `None` for anything else
/// queued (OpenCode's own messages).
fn prompt(out: &mut Map<String, Value>, data: &Value) -> Option<()> {
    let item = data.get("item")?;
    if item.get("type").and_then(Value::as_str) != Some("user") {
        return None;
    }
    copy(out, "prompt", item.pointer("/payload/text"));
    Some(())
}

/// What OpenCode asks to run: its tool, and the resource as that tool's
/// input (`Allow Bash cargo test?`).
fn permission(out: &mut Map<String, Value>, data: &Value) {
    let action = data.get("action").and_then(Value::as_str).unwrap_or("tool");
    let found = TOOLS.iter().find(|(name, ..)| *name == action);
    out.insert("tool_name".into(), claude_name(action).into());
    let resource = data.pointer("/resources/0").and_then(Value::as_str);
    if let (Some((.., field)), Some(resource)) = (found, resource) {
        out.insert("tool_input".into(), json!({ *field: resource }));
    }
}

fn claude_name(tool: &str) -> &str {
    let found = TOOLS.iter().find(|(name, ..)| *name == tool);
    found.map_or(tool, |(_, claude, _)| claude)
}

fn copy(out: &mut Map<String, Value>, key: &str, value: Option<&Value>) {
    if let Some(value) = value.filter(|v| !v.is_null()) {
        out.insert(key.into(), value.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, data: Value) -> Value {
        let mut event = json!({"type": kind, "cwd": "/w"});
        event["data"] = data;
        event
    }

    #[test]
    fn a_turn_reads_as_claude_code_events() {
        let prompt = event(
            "session.inbox.enqueued",
            json!({"sessionID": "s1", "item": {"type": "user", "payload": {"text": "fix it"}}}),
        );
        let prompt = opencode_event(&prompt).expect("kept");
        assert_eq!(
            prompt,
            json!({"prompt": "fix it", "hook_event_name": "UserPromptSubmit", "session_id": "s1", "cwd": "/w"})
        );
        let mut called = event(
            "session.tool.called",
            json!({"sessionID": "s1", "input": {"command": "ls"}}),
        );
        called["tool"] = "shell".into();
        let called = opencode_event(&called).expect("kept");
        assert_eq!(
            (&called["tool_name"], &called["tool_input"]["command"]),
            (&json!("Bash"), &json!("ls"))
        );
        let mut done = event("session.execution.succeeded", json!({"sessionID": "s1"}));
        done["reply"] = "done".into();
        let done = opencode_event(&done).expect("kept");
        assert_eq!(
            (&done["hook_event_name"], &done["last_assistant_message"]),
            (&json!("Stop"), &json!("done"))
        );
    }

    #[test]
    fn permissions_name_the_tool_and_what_it_runs() {
        let ask = event(
            "permission.asked",
            json!({"sessionID": "s1", "action": "shell", "resources": ["echo hi > out.txt"]}),
        );
        let ask = opencode_event(&ask).expect("kept");
        assert_eq!(ask["hook_event_name"], "PermissionRequest");
        assert_eq!(ask["tool_input"], json!({"command": "echo hi > out.txt"}));
        let odd = event("permission.asked", json!({"action": "doom_loop"}));
        let odd = opencode_event(&odd).expect("kept");
        assert_eq!(
            (odd["tool_name"].as_str(), odd.get("tool_input")),
            (Some("doom_loop"), None)
        );
    }

    #[test]
    fn failures_interrupts_and_unknown_events() {
        let failed = event(
            "session.execution.failed",
            json!({"sessionID": "s1", "error": {"type": "api", "message": "rate limited"}}),
        );
        assert_eq!(
            opencode_event(&failed).expect("kept")["error"],
            "rate limited"
        );
        let stopped = event("session.execution.interrupted", json!({"reason": "user"}));
        assert_eq!(
            opencode_event(&stopped).expect("kept")["hook_event_name"],
            "Interrupt"
        );
        let queued = event(
            "session.inbox.enqueued",
            json!({"item": {"type": "system"}}),
        );
        assert_eq!(opencode_event(&queued), None, "not the user's prompt");
        assert_eq!(
            opencode_event(&event("session.step.started", json!({}))),
            None
        );
        assert_eq!(
            opencode_event(&json!({"type": "session.created"})),
            None,
            "no data"
        );
    }
}
