//! The launch picker (`prefix A`): which agent to start in a new tab, each
//! with the command `[agents.<id>]` runs for it, and an optional first
//! prompt typed below the list.

use monarch_core::{Action, AgentConfig, AgentDef, AgentId, AgentRegistry, SESSION_ID};

use super::{LaunchStep, Picker, PickerItem, PickerStep};
use crate::OverlayKey;

const TITLE: &str = "launch an agent";
const KEYS: &str = " ↑↓ agent · type a first prompt (optional) · enter start · esc close ";
const NO_MATCH: &str = "no agents to start";
/// After the command of an agent that can't be handed a first prompt.
const NO_PROMPT: &str = "  (no first prompt)";

/// The agents on offer and the prompt typed for the one chosen. Pure data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPicker {
    picker: Picker,
    /// The agent on each row, and whether it can be handed a prompt.
    ids: Vec<(AgentId, bool)>,
}

impl LaunchPicker {
    /// A picker over the agents on offer in `agents` (those not turned
    /// off), showing the command each one runs.
    #[must_use]
    pub fn new(agents: &AgentRegistry) -> Self {
        let defs: Vec<&AgentDef> = agents.launchable().collect();
        let items = defs.iter().map(|def| item(def)).collect();
        Self {
            picker: Picker::prompt(TITLE, items).with_text(KEYS, NO_MATCH),
            ids: defs
                .iter()
                .map(|def| (def.id.clone(), def.launch.takes_prompt()))
                .collect(),
        }
    }

    /// What is drawn.
    #[must_use]
    pub fn picker(&self) -> &Picker {
        &self.picker
    }

    /// Applies one key: ↑↓ choose the agent, typing writes its first
    /// prompt, Enter starts it, Esc closes. Enter with a prompt on an
    /// agent that can't take one stays open rather than drop the prompt.
    pub fn key(&mut self, key: OverlayKey) -> LaunchStep {
        match self.picker.key(key) {
            PickerStep::Close => LaunchStep::Close,
            PickerStep::Run(_) => self.chosen().unwrap_or(LaunchStep::Open),
            PickerStep::Open | PickerStep::Answer(..) => LaunchStep::Open,
        }
    }

    fn chosen(&self) -> Option<LaunchStep> {
        let (id, takes) = self.ids.get(self.picker.selected_index()?)?;
        let prompt = self.picker.query().trim();
        match (prompt.is_empty(), takes) {
            (true, _) => Some(LaunchStep::Launch(id.clone(), None)),
            (false, true) => Some(LaunchStep::Launch(id.clone(), Some(prompt.to_owned()))),
            (false, false) => None,
        }
    }
}

/// A row: the agent's icon and name, with its command line at the right.
fn item(def: &AgentDef) -> PickerItem {
    let mut detail = command_line(&def.launch);
    if !def.launch.takes_prompt() {
        detail.push_str(NO_PROMPT);
    }
    PickerItem {
        label: format!("{} {}", def.icon, def.name),
        detail,
        // Never run: Enter is handled by row index.
        action: Action::LaunchAgent,
    }
}

/// The command and its arguments, without the session id Monarch adds
/// (`--session-id {session_id}`): what the user wrote, in effect.
fn command_line(config: &AgentConfig) -> String {
    let mut shown = vec![config.command.clone()];
    let args = &config.args;
    for (i, arg) in args.iter().enumerate() {
        let names_id = arg.contains(SESSION_ID);
        let flag_for_id =
            arg.starts_with('-') && args.get(i + 1).is_some_and(|n| n.contains(SESSION_ID));
        if !names_id && !flag_for_id {
            shown.push(arg.clone());
        }
    }
    shown.join(" ")
}

#[cfg(test)]
mod tests {
    use monarch_core::AgentOverride;

    use super::*;

    fn rows(p: &LaunchPicker) -> Vec<(String, String)> {
        p.picker()
            .rows()
            .map(|(i, _)| (i.label.clone(), i.detail.clone()))
            .collect()
    }

    #[test]
    fn rows_show_each_agent_with_its_command() {
        let p = LaunchPicker::new(AgentRegistry::builtin());
        assert_eq!(
            rows(&p),
            [
                ("✻ Claude Code".to_owned(), "claude".to_owned()),
                ("⌬ Codex".to_owned(), "codex".to_owned()),
                ("✦ Gemini CLI".to_owned(), "gemini".to_owned()),
                ("⊡ OpenCode".to_owned(), "opencode".to_owned()),
                ("⬡ Cursor".to_owned(), "cursor-agent".to_owned()),
                ("⧉ GitHub Copilot".to_owned(), "copilot".to_owned()),
                ("⋀ Amp".to_owned(), "amp  (no first prompt)".to_owned()),
            ]
        );
    }

    #[test]
    fn the_users_agents_show_as_configured_and_turned_off_ones_dont() {
        let table = |command: Option<&str>| AgentOverride {
            command: command.map(str::to_owned),
            ..AgentOverride::default()
        };
        let claude = AgentOverride {
            args: Some(vec!["--model".into(), "opus".into()]),
            ..table(Some("/opt/my-claude"))
        };
        let gemini = AgentOverride {
            enabled: Some(false),
            ..table(None)
        };
        let aider = AgentOverride {
            name: Some("Aider".into()),
            ..table(Some("aider"))
        };
        let tables = [("claude", claude), ("gemini", gemini), ("aider", aider)]
            .map(|(id, t)| (id.to_owned(), t))
            .into();
        let (agents, _) = AgentRegistry::with_overrides(&tables);
        let mut p = LaunchPicker::new(&agents);
        let shown = rows(&p);
        assert_eq!(shown[0].1, "/opt/my-claude --model opus");
        assert!(
            !shown.iter().any(|(l, _)| l.contains("Gemini")),
            "{shown:?}"
        );
        assert_eq!(shown.last().map(|(l, _)| l.as_str()), Some("▸ Aider"));
        for _ in 1..shown.len() {
            p.key(OverlayKey::Down);
        }
        assert_eq!(
            p.key(OverlayKey::Enter),
            LaunchStep::Launch(AgentId::new("aider"), None)
        );
    }

    #[test]
    fn the_session_id_and_its_flag_are_left_out_of_the_command_line() {
        let mut config = AgentConfig::for_agent(&AgentId::new("claude"));
        config.args = vec![
            "--model".into(),
            "opus".into(),
            "--session-id".into(),
            SESSION_ID.into(),
        ];
        assert_eq!(command_line(&config), "claude --model opus");
        config.args = vec!["--id={session_id}".into(), "-v".into()];
        assert_eq!(command_line(&config), "claude -v");
    }

    #[test]
    fn enter_launches_the_highlighted_agent_and_esc_closes() {
        let mut p = LaunchPicker::new(AgentRegistry::builtin());
        assert_eq!(p.key(OverlayKey::Down), LaunchStep::Open);
        assert_eq!(
            p.key(OverlayKey::Enter),
            LaunchStep::Launch(AgentId::new("codex"), None)
        );
        let mut p = LaunchPicker::new(AgentRegistry::builtin());
        assert_eq!(
            p.key(OverlayKey::Enter),
            LaunchStep::Launch(AgentId::new("claude"), None)
        );
        assert_eq!(p.key(OverlayKey::Esc), LaunchStep::Close);
    }

    #[test]
    fn typing_writes_a_first_prompt_and_keeps_every_agent() {
        let mut p = LaunchPicker::new(AgentRegistry::builtin());
        for c in "why is ci red?".chars() {
            p.key(OverlayKey::Char(c));
        }
        assert_eq!(rows(&p).len(), 7, "the list never narrows");
        p.key(OverlayKey::Down);
        assert_eq!(
            p.key(OverlayKey::Enter),
            LaunchStep::Launch(AgentId::new("codex"), Some("why is ci red?".into()))
        );
    }

    #[test]
    fn an_agent_that_cant_take_a_prompt_keeps_the_picker_open() {
        let mut p = LaunchPicker::new(AgentRegistry::builtin());
        p.key(OverlayKey::Up);
        p.key(OverlayKey::Char('?'));
        assert_eq!(p.key(OverlayKey::Enter), LaunchStep::Open, "Amp: kept");
        p.key(OverlayKey::Backspace);
        assert_eq!(
            p.key(OverlayKey::Enter),
            LaunchStep::Launch(AgentId::new("amp"), None),
            "no prompt: starts"
        );
    }
}
