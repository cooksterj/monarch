//! Copilot CLI's user-level hooks file Monarch keeps for itself
//! (`~/.copilot/hooks/monarch.json`): `{"version": 1, "hooks": {event:
//! [hook, …]}}`, each hook flat (no matcher groups). A file of its own
//! means a mistake in it can't disable the user's other hooks.

use anyhow::{Context, bail};
use serde_json::{Map, Value, json};

use super::{HookConfig, HookSlot};

/// The parsed hooks file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CopilotHooks {
    root: Map<String, Value>,
}

impl CopilotHooks {
    /// Parses `text`; an empty or missing file has no hooks yet.
    pub fn parse(text: Option<&str>) -> anyhow::Result<Self> {
        let text = text.unwrap_or_default();
        if text.trim().is_empty() {
            let mut root = Map::new();
            root.insert("version".into(), 1.into());
            return Ok(Self { root });
        }
        let Value::Object(root) = serde_json::from_str(text).context("not valid JSON")? else {
            bail!("expected a JSON object");
        };
        Ok(Self { root })
    }

    fn entries(&self, event: &str) -> Option<&Vec<Value>> {
        self.root.get("hooks")?.get(event)?.as_array()
    }

    fn entries_mut(&mut self, event: &str) -> Option<&mut Vec<Value>> {
        self.root.get_mut("hooks")?.get_mut(event)?.as_array_mut()
    }
}

impl HookConfig for CopilotHooks {
    fn events(&self) -> Vec<String> {
        let hooks = self.root.get("hooks").and_then(Value::as_object);
        hooks.into_iter().flat_map(|h| h.keys().cloned()).collect()
    }

    fn slots(&self, event: &str) -> Vec<HookSlot> {
        let entries = self.entries(event).into_iter().flatten().enumerate();
        entries
            .filter_map(|(i, hook)| {
                let command = hook.get("command").or_else(|| hook.get("bash"))?;
                Some(HookSlot::new(i, 0, command.as_str()?))
            })
            .collect()
    }

    fn editable(&self, event: &str) -> bool {
        match self.root.get("hooks") {
            None => true,
            Some(Value::Object(hooks)) => hooks.get(event).is_none_or(Value::is_array),
            Some(_) => false,
        }
    }

    fn set_command(&mut self, event: &str, slot: &HookSlot, command: &str) {
        let hook = self.entries_mut(event).and_then(|e| e.get_mut(slot.group));
        if let Some(Value::Object(hook)) = hook {
            hook.remove("bash");
            hook.insert("command".into(), command.into());
        }
    }

    fn remove(&mut self, event: &str, slot: &HookSlot) {
        let Some(entries) = self.entries_mut(event) else {
            return;
        };
        if slot.group < entries.len() {
            entries.remove(slot.group);
        }
        if entries.is_empty()
            && let Some(Value::Object(all)) = self.root.get_mut("hooks")
        {
            all.shift_remove(event);
        }
    }

    fn append(&mut self, event: &str, command: &str, timeout: u32) {
        let hook = json!({ "type": "command", "command": command, "timeoutSec": timeout });
        let hooks = self.root.entry("hooks").or_insert_with(|| json!({}));
        if let Some(hooks) = hooks.as_object_mut() {
            let entries = hooks.entry(event).or_insert_with(|| json!([]));
            if let Some(entries) = entries.as_array_mut() {
                entries.push(hook);
            }
        }
    }

    fn render(&self) -> String {
        let mut text = serde_json::to_string_pretty(&self.root).unwrap_or_default();
        text.push('\n');
        text
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::HookCommand;
    use crate::setup::HookLine;

    fn line() -> HookLine {
        HookLine::new(Path::new("monarch"), HookCommand::Copilot)
    }

    #[test]
    fn installs_flat_hooks_once_and_uninstalls_them() {
        let mut hooks = CopilotHooks::parse(None).expect("empty");
        let added = hooks.install(&line());
        assert_eq!(added.len(), HookCommand::Copilot.events().len());
        let text = hooks.render();
        let parsed: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(parsed["version"], 1);
        let stop = &parsed["hooks"]["Stop"][0];
        assert_eq!(stop["command"], "monarch hook copilot");
        assert_eq!(
            (stop["type"].as_str(), stop["timeoutSec"].as_u64()),
            (Some("command"), Some(5))
        );
        let mut again = CopilotHooks::parse(Some(&text)).expect("ours");
        let unchanged = again.install(&line());
        assert!(unchanged.iter().all(|c| !c.kind.edits()), "{unchanged:?}");
        again.uninstall(HookCommand::Copilot);
        assert!(again.events().is_empty(), "{}", again.render());
    }

    #[test]
    fn other_hooks_in_the_file_stay() {
        let text =
            r#"{"version": 1, "hooks": {"Stop": [{"type": "command", "bash": "say done"}]}}"#;
        let mut hooks = CopilotHooks::parse(Some(text)).expect("parses");
        hooks.install(&line());
        assert_eq!(hooks.slots("Stop").len(), 2, "{}", hooks.render());
        hooks.uninstall(HookCommand::Copilot);
        assert_eq!(hooks.slots("Stop")[0].command, "say done");
        assert!(CopilotHooks::parse(Some("[]")).is_err());
    }
}
