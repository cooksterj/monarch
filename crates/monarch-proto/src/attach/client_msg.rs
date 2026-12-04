//! Messages from an attached client to the server.

use monarch_core::{Action, AgentId, Direction, PaneId};
use serde::{Deserialize, Serialize};

use super::{HostInfo, SelectShape};
use crate::{GridPoint, NewWorktree, ScreenSize};

/// One client → server attach-stream message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ClientMsg {
    /// Bytes for a pane's program, already filtered for that pane.
    Input {
        /// Target pane.
        pane: PaneId,
        /// Exact bytes to write to its PTY.
        bytes: Vec<u8>,
    },
    /// The client's window size changed.
    Resize(ScreenSize),
    /// What the client learned by probing its host terminal.
    HostInfo(HostInfo),
    /// Move input focus to a pane.
    Focus(PaneId),
    /// Scroll a pane's view: positive into history, negative toward live.
    Scroll {
        /// Target pane.
        pane: PaneId,
        /// Lines to scroll.
        lines: i32,
    },
    /// Scroll a pane so absolute line `top` (0 = oldest scrollback line)
    /// is the first one shown, as near as history allows.
    ScrollTo {
        /// Target pane.
        pane: PaneId,
        /// The line to show at the top.
        top: i64,
    },
    /// The client lost track of a pane (sequence gap); send a snapshot.
    Resync(PaneId),
    /// Round-trip probe; the server answers with `Pong` and the same token.
    Ping(u64),
    /// The client is leaving; the session keeps running.
    Detach,
    /// Run a session command (split, focus, tabs…).
    Action(Action),
    /// Find `query` in a pane's screen and scrollback, starting just past
    /// `from` and wrapping around; answered with `ServerMsg::SearchResult`.
    Search {
        /// Pane to search.
        pane: PaneId,
        /// Plain text (not a pattern); case-insensitive unless it has
        /// capitals.
        query: String,
        /// Where the search starts (the copy-mode cursor).
        from: GridPoint,
        /// Search towards older output.
        backward: bool,
    },
    /// Copy a range of a pane's grid, scrollback included, to this
    /// client's clipboard; answered with `ServerMsg::Clipboard`.
    Copy {
        /// Pane to copy from.
        pane: PaneId,
        /// One end of the range.
        start: GridPoint,
        /// The other end, inclusive.
        end: GridPoint,
        /// How the range becomes text.
        shape: SelectShape,
    },
    /// Read the uncommitted changes in the checkout a pane works in;
    /// answered with `ServerMsg::Review`.
    Review(PaneId),
    /// Open a file from a pane's checkout in an editor, in a pane zoomed
    /// over the focused one; closing the editor gives the layout back.
    Edit {
        /// The pane whose checkout holds the file.
        pane: PaneId,
        /// The file, relative to the checkout's top directory.
        path: String,
        /// The editor command, run by `sh` with the file as its last
        /// argument (as git runs `$EDITOR`).
        editor: String,
        /// The line to open at (from 1), if any.
        line: Option<usize>,
    },
    /// Make a worktree and open a tab in it (as the API's
    /// `worktree.create`); answered with `ServerMsg::WorktreeMade`.
    NewWorktree(NewWorktree),
    /// List the worktrees of every repository the session's panes work
    /// in, then of every repository directly inside these folders
    /// (`[projects].roots`, home already expanded); answered with
    /// `ServerMsg::Worktrees`.
    Worktrees(Vec<String>),
    /// Open a tab with a shell in this worktree directory.
    OpenWorktree(String),
    /// Remove this worktree (its branch stays); answered with
    /// `ServerMsg::WorktreeRemoved`.
    RemoveWorktree(String),
    /// Name the tab holding `pane`; a blank name gives the automatic one
    /// (its focused pane's) back.
    RenameTab {
        /// Any pane in the tab.
        pane: PaneId,
        /// The new name.
        name: String,
    },
    /// Name `pane`; a blank name gives the automatic one (its title or
    /// program) back.
    RenamePane {
        /// The pane.
        pane: PaneId,
        /// The new name.
        name: String,
    },
    /// Type `text` into `pane` as the API's `pane.send` does (one paste
    /// when the program takes pastes), then Enter if `enter`.
    Send {
        /// The pane.
        pane: PaneId,
        /// What to type.
        text: String,
        /// Press Enter after it.
        enter: bool,
    },
    /// Why `pane`'s agent is in its state (as the API's `agent.explain`);
    /// answered with `ServerMsg::Explained`.
    Explain(PaneId),
    /// Start this agent in a new tab, in the focused pane's directory (as
    /// `prefix c` starts a shell). The tab reaches every client through
    /// the layout.
    LaunchAgent {
        /// The agent.
        kind: AgentId,
        /// Its first prompt, for an agent that can be handed one.
        prompt: Option<String>,
    },
    /// Type `text` into `pane`'s agent and press Enter once it is at its
    /// prompt: at once if it is, else when it finishes its turn or you
    /// answer it (prompts for one agent go one per turn, oldest first).
    SendWhenReady {
        /// The agent's pane.
        pane: PaneId,
        /// The prompt.
        text: String,
    },
    /// Start each agent in `kinds` beside the focused pane, each given
    /// `prompt` as its first message (the ask composer, when no agent
    /// running suits). They reach every client through the layout.
    LaunchWithPrompt {
        /// The agents, one pane each.
        kinds: Vec<AgentId>,
        /// What each is asked first.
        prompt: String,
    },
    /// A mouse drag on a divider: put the divider on `pane`'s `dir` side
    /// at column (or row, for `Up`/`Down`) `to` of the pane area.
    DragDivider {
        /// The pane the divider borders.
        pane: PaneId,
        /// Which of its sides.
        dir: Direction,
        /// Where the divider should sit, in pane-area cells.
        to: u16,
    },
    /// List the files in the checkout a pane works in; answered with
    /// `ServerMsg::Files`.
    ListFiles(PaneId),
    /// Read and highlight a file from a pane's checkout; answered with
    /// `ServerMsg::FileOpened`.
    OpenFile {
        /// The pane whose checkout holds the file.
        pane: PaneId,
        /// The file, from the checkout's top.
        path: String,
    },
    /// Read a range of a pane's grid, scrollback included, to quote to an
    /// agent; answered with `ServerMsg::Quote` (as `Copy`, but the text
    /// comes back to the client instead of going to the clipboard).
    Quote {
        /// Pane to read from.
        pane: PaneId,
        /// One end of the range.
        start: GridPoint,
        /// The other end, inclusive.
        end: GridPoint,
        /// How the range becomes text.
        shape: SelectShape,
    },
    /// Open the file a selection names (`src/a.rs`, `a.rs:42`), found
    /// from the pane's directory; answered with `ServerMsg::ViewFile` when
    /// it names one, else `ServerMsg::NotAFile` with the text.
    ViewSelected {
        /// Pane the selection is in.
        pane: PaneId,
        /// One end of the selection.
        start: GridPoint,
        /// The other end, inclusive.
        end: GridPoint,
    },
    /// Drop a prompt queued for `pane`'s agent by `SendWhenReady` before
    /// it is typed in: the first still waiting that reads `text` (by text,
    /// not position, so one typed in meanwhile can't shift another out).
    DropQueued {
        /// The agent's pane.
        pane: PaneId,
        /// The prompt, as its status listed it.
        text: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_keeps_bytes_verbatim() {
        let msg = ClientMsg::Input {
            pane: PaneId(1),
            bytes: b"\x1b[A".to_vec(),
        };
        assert!(matches!(msg, ClientMsg::Input { ref bytes, .. } if bytes == b"\x1b[A"));
    }

    #[test]
    fn sends_survive_the_attach_encoding() {
        let msg = ClientMsg::Send {
            pane: PaneId(3),
            text: "Review note on a.rs:\n\nfix it".into(),
            enter: true,
        };
        let bytes = postcard::to_allocvec(&msg).expect("encode");
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).ok(), Some(msg));
    }

    #[test]
    fn a_selection_to_view_survives_the_attach_encoding() {
        let msg = ClientMsg::ViewSelected {
            pane: PaneId(2),
            start: GridPoint { line: 4, col: 3 },
            end: GridPoint { line: 4, col: 12 },
        };
        let bytes = postcard::to_allocvec(&msg).expect("encode");
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).ok(), Some(msg));
    }

    #[test]
    fn quotes_survive_the_attach_encoding() {
        let msg = ClientMsg::Quote {
            pane: PaneId(2),
            start: GridPoint { line: -40, col: 0 },
            end: GridPoint { line: 3, col: 79 },
            shape: SelectShape::Lines,
        };
        let bytes = postcard::to_allocvec(&msg).expect("encode");
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).ok(), Some(msg));
    }

    #[test]
    fn divider_drags_survive_the_attach_encoding() {
        let msg = ClientMsg::DragDivider {
            pane: PaneId(4),
            dir: Direction::Down,
            to: 17,
        };
        let bytes = postcard::to_allocvec(&msg).expect("encode");
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).ok(), Some(msg));
    }

    #[test]
    fn launches_survive_the_attach_encoding() {
        let msg = ClientMsg::LaunchAgent {
            kind: AgentId::new("codex"),
            prompt: Some("fix the build".into()),
        };
        let bytes = postcard::to_allocvec(&msg).expect("encode");
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).ok(), Some(msg));
        let msg = ClientMsg::LaunchWithPrompt {
            kinds: monarch_core::AgentRegistry::builtin()
                .ids()
                .cloned()
                .collect(),
            prompt: "why?".into(),
        };
        let bytes = postcard::to_allocvec(&msg).expect("encode");
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).ok(), Some(msg));
    }

    #[test]
    fn dropping_a_queued_prompt_survives_the_attach_encoding() {
        let msg = ClientMsg::DropQueued {
            pane: PaneId(4),
            text: "why?".into(),
        };
        let bytes = postcard::to_allocvec(&msg).expect("encode");
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).ok(), Some(msg));
    }

    #[test]
    fn renames_survive_the_attach_encoding() {
        let msg = ClientMsg::RenameTab {
            pane: PaneId(2),
            name: "api".into(),
        };
        let bytes = postcard::to_allocvec(&msg).expect("encode");
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).ok(), Some(msg));
    }
}
