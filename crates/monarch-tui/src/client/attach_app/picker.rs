//! Running actions, and the pop-ups that choose one: the command palette
//! and the go-to picker.

use monarch_core::{Action, AgentState};
use monarch_proto::ClientMsg;

use super::AttachApp;
use crate::client::AttachOutcome;
use crate::{GoToPane, GoToPicker, OverlayKey, Picker, PickerItem, PickerStep};

impl AttachApp {
    /// Runs `action`: client actions here, the rest on the server.
    pub(super) fn run_action(&mut self, action: Action) -> Option<AttachOutcome> {
        match action {
            Action::Detach => {
                let _ = self.link.send(&ClientMsg::Detach);
                return Some(AttachOutcome::Detached);
            }
            Action::ToggleMouse => self.toggle_mouse(),
            Action::CommandPalette => self.open_picker(self.palette()),
            Action::GoToPane => self.open_goto(),
            Action::Inbox => self.open_picker(self.inbox()),
            Action::NextBlocked => self.next_blocked(),
            Action::AgentInfo => self.open_agent_info(),
            Action::LaunchAgent => self.open_launch(),
            Action::Ask => self.open_ask(),
            Action::Review => self.open_review(),
            Action::OpenFile => self.open_file_picker(),
            Action::NewWorktree => self.open_worktree_form(),
            Action::Projects => self.open_projects(),
            Action::Sessions => self.open_sessions(),
            Action::RenameTab => self.open_rename_tab(),
            Action::RenamePane => self.open_rename_pane(),
            Action::CopyMode => self.open_copy(),
            Action::ToggleSidebar => self.toggle_sidebar(),
            Action::FoldProject | Action::FoldSubagents => self.fold_focused(action),
            Action::ReloadConfig => self.reload_config(),
            Action::Help => self.open_help(),
            Action::Welcome => self.open_welcome(),
            action => {
                let _ = self.link.send(&ClientMsg::Action(action));
            }
        }
        None
    }

    /// Feeds host input to the open pop-up or copy mode; keys after the
    /// one that closes it are dropped.
    pub(super) fn on_overlay_input(&mut self, bytes: &[u8]) -> Option<AttachOutcome> {
        if self.popups.menu.is_some() {
            return self.menu_input(bytes);
        }
        if self.popups.welcome.is_some() {
            self.welcome_input();
        } else if self.popups.help.is_some() {
            self.help_input(bytes);
        } else if self.popups.info.is_some() {
            self.info_input(bytes);
        } else if self.popups.ask.is_some() {
            self.ask_input(bytes);
        } else if self.popups.note.is_some() {
            self.note_input(bytes);
        } else if self.popups.review.is_some() {
            self.review_input(bytes);
        } else if self.popups.files.is_some() {
            self.file_picker_input(bytes);
        } else if self.popups.viewer.is_some() {
            return self.viewer_input(bytes);
        } else if self.popups.form.is_some() {
            self.worktree_input(bytes);
        } else if self.popups.projects.is_some() {
            self.projects_input(bytes);
        } else if self.popups.launch.is_some() {
            self.launch_input(bytes);
        } else if self.popups.namer.is_some() {
            self.rename_input(bytes);
        } else if self.popups.sessions.is_some() {
            return self.sessions_input(bytes);
        } else if self.popups.goto.is_some() {
            return self.goto_input(bytes);
        } else if self.popups.picker.is_some() {
            return self.picker_input(bytes);
        } else {
            self.copy_input(bytes);
        }
        None
    }

    /// Keys while the go-to picker is open.
    fn goto_input(&mut self, bytes: &[u8]) -> Option<AttachOutcome> {
        for key in OverlayKey::decode(bytes) {
            let Some(goto) = self.popups.goto.as_mut() else {
                break;
            };
            self.dirty = true;
            match goto.key(key) {
                PickerStep::Open | PickerStep::Answer(..) => {}
                PickerStep::Close => self.close_goto(),
                PickerStep::Run(action) => {
                    self.close_goto();
                    return self.run_action(action);
                }
            }
        }
        None
    }

    /// Keys while the palette or inbox is open.
    fn picker_input(&mut self, bytes: &[u8]) -> Option<AttachOutcome> {
        for key in OverlayKey::decode(bytes) {
            let Some(picker) = self.popups.picker.as_mut() else {
                break;
            };
            self.dirty = true;
            match picker.key(key) {
                PickerStep::Open => {}
                PickerStep::Answer(row, key) => self.answer(row, key),
                PickerStep::Close => self.close_picker(),
                PickerStep::Run(action) => {
                    self.close_picker();
                    return self.run_action(action);
                }
            }
        }
        if self.popups.picker.is_none() && self.copy.is_none() {
            self.focus.set_overlay(false);
        }
        None
    }

    pub(super) fn open_picker(&mut self, picker: Picker) {
        self.popups.picker = Some(picker);
        self.focus.set_overlay(true);
        self.dirty = true;
    }

    fn close_picker(&mut self) {
        self.popups.picker = None;
        self.focus.set_overlay(self.any_overlay());
        self.dirty = true;
    }

    /// `prefix g`: the go-to picker over every pane.
    fn open_goto(&mut self) {
        self.popups.goto = Some(GoToPicker::new(self.go_to_panes()));
        self.focus.set_overlay(true);
        self.dirty = true;
    }

    fn close_goto(&mut self) {
        self.popups.goto = None;
        self.focus.set_overlay(self.any_overlay());
        self.dirty = true;
    }

    /// Keeps an open go-to picker in step with the panes and their agents.
    pub(super) fn refresh_goto(&mut self) {
        if self.popups.goto.is_some() {
            let panes = self.go_to_panes();
            if let Some(goto) = self.popups.goto.as_mut() {
                goto.refresh(panes);
            }
        }
    }

    /// Every action but the palette itself, then each tab, with its key.
    fn palette(&self) -> Picker {
        let keymap = &self.opts.keymap;
        let tabs = self.state.layout().map_or(0, |l| l.tabs.len());
        let tabs = (1..=tabs).filter_map(|n| u8::try_from(n).ok().map(Action::SelectTab));
        let items = Action::catalogue()
            .into_iter()
            .filter(|a| *a != Action::CommandPalette)
            .chain(tabs)
            .map(|a| {
                let key = keymap.key_for(a).map(|k| k.to_string());
                PickerItem::for_action(a, key.unwrap_or_default())
            })
            .collect();
        Picker::new("command palette", items)
    }

    /// Every pane in every tab, with its agent's state.
    fn go_to_panes(&self) -> Vec<GoToPane> {
        let focus = self.state.focus();
        self.state
            .all_panes()
            .into_iter()
            .map(|(tab, pane, name)| GoToPane {
                tab,
                pane,
                name: name.to_owned(),
                state: self
                    .state
                    .agent_status(pane)
                    .map_or(AgentState::Unknown, |s| s.state),
                here: Some(pane) == focus,
            })
            .collect()
    }
}
