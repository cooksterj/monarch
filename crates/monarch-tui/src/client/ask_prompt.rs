//! The ask composer: a prompt for an agent, the agent it goes to, and
//! what it quotes (a selection or a review hunk, or nothing).

use monarch_core::{Action, AgentId, AgentRegistry, AgentState};

use super::{AskStep, AskTarget, Picker, Quote};
use crate::{OverlayKey, PickerItem, PickerStep};

/// The footer while new agents start beside the pane, and while they
/// start in worktrees: each names what `^t` switches to.
const KEYS: &str = " enter send · tab agent · ^t worktree · esc cancel ";
const KEYS_WORKTREE: &str = " enter send · tab agent · ^t beside · esc cancel ";
/// Below the agents running: starting new ones, asked the prompt first,
/// beside the pane or each in a new worktree.
const START_DETAIL: &str = "start beside, asked this";
const WORKTREE_DETAIL: &str = "new worktree, asked this";

/// The prompt typed so far over the agents it can go to, ranked, and the
/// quote. Pure data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskPrompt {
    picker: Picker,
    targets: Vec<AskTarget>,
    quote: Option<Quote>,
    /// New agents start each in a new worktree instead of beside the pane.
    worktree: bool,
}

impl AskPrompt {
    /// A composer quoting `quote` to one of `targets`, best first.
    #[must_use]
    pub fn new(quote: Option<Quote>, mut targets: Vec<AskTarget>) -> Self {
        AskTarget::rank(&mut targets);
        let title = match &quote {
            Some(quote) => format!("ask about {}", quote.summary()),
            None => "ask an agent".to_owned(),
        };
        let picker =
            Picker::prompt(title, items(&targets, false)).with_text(KEYS, "no agent to ask");
        Self {
            picker,
            targets,
            quote,
            worktree: false,
        }
    }

    /// What it quotes.
    #[must_use]
    pub fn quote(&self) -> Option<&Quote> {
        self.quote.as_ref()
    }

    /// The picker it draws as.
    #[must_use]
    pub fn picker(&self) -> &Picker {
        &self.picker
    }

    /// Whether new agents start in worktrees (`^t`) rather than beside.
    #[must_use]
    pub fn in_worktree(&self) -> bool {
        self.worktree
    }

    /// Replaces the agents (their states change while it is open),
    /// keeping the highlight on the same agent.
    pub fn refresh(&mut self, mut targets: Vec<AskTarget>) {
        AskTarget::rank(&mut targets);
        self.picker.refresh(items(&targets, self.worktree));
        self.targets = targets;
    }

    /// `^t`: new agents start in worktrees, or beside the pane again.
    fn toggle_worktree(&mut self) {
        self.worktree = !self.worktree;
        self.picker.refresh(items(&self.targets, self.worktree));
        self.picker
            .set_keys(if self.worktree { KEYS_WORKTREE } else { KEYS });
    }

    /// One key: type the prompt, Tab or the arrows choose the agent (or
    /// new ones), Enter sends to it (queued until it is at its prompt, if
    /// it is busy or waiting on you) or starts the new ones with it, Esc
    /// closes.
    pub fn key(&mut self, key: OverlayKey) -> AskStep {
        if key == OverlayKey::Ctrl('t') {
            self.toggle_worktree();
            return AskStep::Open;
        }
        let chosen = match self.picker.key(key) {
            PickerStep::Run(action) => action,
            PickerStep::Close => return AskStep::Close,
            _ => return AskStep::Open,
        };
        let ask = self.picker.query().trim();
        if ask.is_empty() {
            return AskStep::Refuse("write what to ask first".into());
        }
        let text = match &self.quote {
            Some(quote) => quote.message(ask),
            None => ask.to_owned(),
        };
        match chosen {
            Action::FocusPane(pane) => match self.targets.iter().find(|t| t.pane == pane) {
                Some(target) if target.ready() => AskStep::Send { pane, text },
                Some(target) if target.state == AgentState::Exited => {
                    AskStep::Refuse(target.not_ready().unwrap_or_default())
                }
                Some(_) => AskStep::Queue { pane, text },
                None => AskStep::Open,
            },
            Action::LaunchAgent => self.start(text, ask.to_owned()),
            _ => AskStep::Open,
        }
    }

    /// Enter on a start row: its agents, beside the pane or each in a new
    /// worktree, asked `text` (the user's `words` plus the quote).
    fn start(&self, text: String, words: String) -> AskStep {
        let index = self.picker.selected_index();
        let kinds =
            index.and_then(|i| starts().into_iter().nth(i.checked_sub(self.targets.len())?));
        match kinds {
            None => AskStep::Open,
            Some(kinds) if self.worktree => AskStep::StartInWorktree { kinds, text, words },
            Some(kinds) => AskStep::Start { kinds, text },
        }
    }
}

/// The rows: the agents running, then each new one to start, then all of
/// them at once; the start rows say where they start.
fn items(targets: &[AskTarget], worktree: bool) -> Vec<PickerItem> {
    let detail = if worktree {
        WORKTREE_DETAIL
    } else {
        START_DETAIL
    };
    let start = starts().into_iter().map(|kinds| {
        let names: Vec<String> = kinds.iter().map(AgentId::display_name).collect();
        let who = match names.as_slice() {
            [one] => (*one).to_owned(),
            [a, b] => format!("{a} and {b}"),
            many => format!("each agent ({})", many.len()),
        };
        PickerItem {
            label: format!("+ new {who}"),
            detail: detail.to_owned(),
            action: Action::LaunchAgent,
        }
    });
    targets.iter().map(AskTarget::item).chain(start).collect()
}

/// What the start rows start, in order: each agent on offer that takes a
/// first prompt on its command line alone, then all of them together.
fn starts() -> Vec<Vec<AgentId>> {
    let all: Vec<AgentId> = AgentRegistry::current()
        .launchable()
        .filter(|def| def.launch.takes_prompt())
        .map(|def| def.id.clone())
        .collect();
    let mut starts: Vec<Vec<AgentId>> = all.iter().map(|k| vec![k.clone()]).collect();
    if all.len() > 1 {
        starts.push(all);
    }
    starts
}

#[cfg(test)]
mod tests {
    use monarch_core::{AgentState, PaneId};

    use super::*;

    fn target(pane: u32, state: AgentState) -> AskTarget {
        AskTarget {
            pane: PaneId(pane),
            tab: 0,
            name: "codex".into(),
            state,
            same_checkout: false,
        }
    }

    fn typed(prompt: &mut AskPrompt, text: &str) {
        for c in text.chars() {
            assert_eq!(prompt.key(OverlayKey::Char(c)), AskStep::Open);
        }
    }

    fn quoted() -> Option<Quote> {
        Some(Quote::Screen {
            pane: PaneId(9),
            text: "panic!()".into(),
        })
    }

    #[test]
    fn enter_sends_the_ask_and_quote_to_a_ready_agent() {
        let targets = vec![target(1, AgentState::Working), target(2, AgentState::Idle)];
        let mut prompt = AskPrompt::new(quoted(), targets);
        assert_eq!(prompt.picker().title(), "ask about 1 line from pane 9");
        assert_eq!(prompt.quote().map(Quote::pane), Some(PaneId(9)));
        typed(&mut prompt, "why?");
        assert_eq!(
            prompt.key(OverlayKey::Enter),
            AskStep::Send {
                pane: PaneId(2),
                text: "why?\n\nSelected in pane 9:\n```\npanic!()\n```".into()
            },
            "the idle agent is offered first"
        );
    }

    #[test]
    fn busy_or_blocked_agents_queue_exited_and_blank_asks_are_refused() {
        let targets = vec![
            target(1, AgentState::Blocked),
            target(2, AgentState::Idle),
            target(3, AgentState::Exited),
        ];
        let mut prompt = AskPrompt::new(None, targets);
        assert_eq!(prompt.picker().title(), "ask an agent");
        assert_eq!(
            prompt.key(OverlayKey::Enter),
            AskStep::Refuse("write what to ask first".into())
        );
        typed(&mut prompt, "go");
        prompt.key(OverlayKey::Tab);
        assert_eq!(
            prompt.key(OverlayKey::Enter),
            AskStep::Queue {
                pane: PaneId(1),
                text: "go".into()
            },
            "waiting on you: sent once you have answered"
        );
        prompt.key(OverlayKey::Tab);
        let AskStep::Refuse(why) = prompt.key(OverlayKey::Enter) else {
            panic!("an exited agent takes nothing");
        };
        assert!(why.contains("has exited"), "{why}");
        prompt.refresh(vec![
            target(1, AgentState::Done),
            target(2, AgentState::Idle),
            target(3, AgentState::Exited),
        ]);
        assert_eq!(prompt.key(OverlayKey::Esc), AskStep::Close);
    }

    #[test]
    fn with_no_agents_enter_starts_one_asked_the_prompt() {
        let mut prompt = AskPrompt::new(quoted(), Vec::new());
        typed(&mut prompt, "why?");
        assert_eq!(
            prompt.key(OverlayKey::Enter),
            AskStep::Start {
                kinds: vec![AgentId::new("claude")],
                text: "why?\n\nSelected in pane 9:\n```\npanic!()\n```".into()
            }
        );
    }

    #[test]
    fn new_agents_are_offered_after_the_running_ones_and_all_at_once_last() {
        let mut prompt = AskPrompt::new(None, vec![target(1, AgentState::Idle)]);
        let labels: Vec<&str> = prompt
            .picker()
            .rows()
            .map(|(i, _)| i.label.as_str())
            .collect();
        assert!(labels[0].ends_with("codex"), "{labels:?}");
        assert_eq!(
            labels[1..],
            [
                "+ new Claude Code",
                "+ new Codex",
                "+ new Gemini CLI",
                "+ new OpenCode",
                "+ new Cursor",
                "+ new GitHub Copilot",
                "+ new each agent (6)"
            ],
            "Amp takes no first prompt, so it isn't offered"
        );
        typed(&mut prompt, "go");
        for _ in 0..7 {
            prompt.key(OverlayKey::Tab);
        }
        assert_eq!(
            prompt.key(OverlayKey::Enter),
            AskStep::Start {
                kinds: AgentRegistry::builtin()
                    .ids()
                    .filter(|id| id.as_str() != "amp")
                    .cloned()
                    .collect(),
                text: "go".into()
            }
        );
    }

    #[test]
    fn ctrl_t_starts_new_agents_in_worktrees_and_back_beside() {
        let mut prompt = AskPrompt::new(quoted(), vec![target(1, AgentState::Idle)]);
        assert!(!prompt.in_worktree(), "beside the pane by default");
        typed(&mut prompt, "why?");
        prompt.key(OverlayKey::Tab);
        prompt.key(OverlayKey::Tab);
        assert_eq!(prompt.key(OverlayKey::Ctrl('t')), AskStep::Open);
        assert!(prompt.in_worktree());
        assert_eq!(prompt.picker().query(), "why?", "the prompt is kept");
        let (row, _) = prompt.picker().rows().nth(2).expect("codex row");
        assert_eq!(row.detail, WORKTREE_DETAIL);
        assert_eq!(prompt.picker().text().map(|t| t.0), Some(KEYS_WORKTREE));
        prompt.refresh(vec![target(1, AgentState::Working)]);
        assert_eq!(
            prompt.key(OverlayKey::Enter),
            AskStep::StartInWorktree {
                kinds: vec![AgentId::new("codex")],
                text: "why?\n\nSelected in pane 9:\n```\npanic!()\n```".into(),
                words: "why?".into(),
            },
            "the highlight stayed on Codex through the toggle and a refresh"
        );
        prompt.key(OverlayKey::Ctrl('t'));
        assert!(!prompt.in_worktree());
        assert_eq!(prompt.picker().text().map(|t| t.0), Some(KEYS));
        assert!(matches!(
            prompt.key(OverlayKey::Enter),
            AskStep::Start { .. }
        ));
    }
}
