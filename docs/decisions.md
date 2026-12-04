# Decisions

Why Monarch is built the way it is. One entry per decision: what was chosen, and why. Add an entry
when a PR makes a real choice between alternatives; don't record what the code or the changelog
already says. Dates are when the decision was made.

## Product

- **Win on attention, not features** (2026-10-23). Herdr is the incumbent (Rust, Apache-2.0, 22
  detection manifests, socket API, plugins). Monarch competes on seeing which agent needs you, and
  on never degrading the terminal: anything in a pane behaves as it would in a bare terminal.
- **Prefix-only keys, `Ctrl-b` by default, fully rebindable; presets `monarch`, `tmux`, `herdr`**
  (2026-10-23). Taking no keys from programs in panes is the choice most consistent with not
  degrading the terminal. The key popup recovers discoverability for the second key.
- **A TUI with a detachable server, like tmux** (2026-10-23). It runs in the user's own terminal and
  over SSH, and agents keep running when the client goes.
- **No notifications** (2026-10-25, user's decision: "a user can always just look at Monarch"). The
  sidebar and inbox are the attention surface; no toasts, host OSC forwarding or bells.
- **The status line marks waiting tabs and counts waiting agents** (2026-11-30), so attention shows
  with the sidebar hidden or another tab shown, without taking a row from the panes. Its glyphs
  are still, not animated like the sidebar's: they need no extra frames. On a narrow row the
  key hint stays, then the count; the mouse badge goes first.
- **macOS and Linux only for v1** (2026-10-23). Unix sockets and PTYs; Windows later behind the same
  traits.
- **Named layouts parked** (2026-11-08, user's decision).
- **Next, set Monarch apart by taking agent work all the way to merged** (2026-11-19). The
  competitors now match its rows in the comparison table, and all of them stop at showing the diff.
  Monarch creates the worktrees and reads every agent's diff, so landing a change, warning about
  overlapping edits and best-of-N build on what it already has. Hook data powers the per-turn
  record, which tools that read the screen can't produce reliably. Several machines in one view
  and plugins stay out of scope: there, others are already ahead.
- **Ask from a selection comes first** (2026-11-21, user's decision). Getting code in front of an
  agent is the most frequent step in the loop and is copy, switch, paste today. `prefix e` was the
  free key in every preset. Enter sends at once only to an idle agent: typing into a blocked one
  could answer its approval prompt. With no agent there, it starts one rather than refusing. Starting
  agents with a prompt is also what best-of-N needs, so that work builds on this.

## Terminal

- **Rust** (2026-10-23). PTY and VT work is bound by throughput and latency, and it ships as one
  static binary. Python was rejected: `pyte` is slow and incomplete for full-screen agent TUIs and
  distribution is fragile.
- **`alacritty_terminal` 0.26 behind an `Engine` trait** (2026-10-23). libghostty-vt (Herdr's engine)
  needs Zig and network access at build time, which breaks `cargo install`. Ghostty can be an
  opt-in backend later.
- **Panes get `TERM=xterm-256color` and `TERM_PROGRAM=monarch`; Monarch never impersonates the host
  terminal** (2026-10-23). A program told it is in iTerm2 would send iTerm2's image and escape
  protocols, which Monarch can't honour. The cost: Claude Code sends no OSC 9 to Monarch, so hooks
  are the primary state signal.
- **An `OscTap` pre-parser rather than a second parser or a fork** (2026-10-23). vte's `Performer`
  is private and unknown OSCs are only logged, so a byte-level, `memchr`-gated scanner intercepts
  OSC 9/99/777/7/133/52; a second `vte::Parser` would cost 1.5–2× parse CPU on the hot path and is
  kept only as the test oracle.
- **Emoji presentation selectors make the glyph wide in the grid** (2026-11-12). Hosts, ratatui and
  Ink (Claude Code) give `⚠️` two cells; alacritty gave one, which put the program's later cursor
  moves on the wrong cells. `PresentationHandler` widens the pair as the emulator writes it.
- **The client re-homes the cursor after every non-ASCII glyph** (2026-11-08). Hosts disagree on
  some glyph widths; trusting the cursor only after ASCII confines a disagreement to that glyph's
  own cells instead of shifting the rest of the row.

## Server and protocol

- **Server-side emulation with cell-grid deltas to clients, not raw PTY bytes** (2026-10-23). The
  server must emulate anyway (agent state, restore, reading a pane); raw forwarding needs a
  re-serialiser and mode replay, and agent TUIs redraw far more bytes than their net change in
  cells.
- **postcard frames with a `u32` length** (2026-10-23). bincode, the first choice, is unmaintained
  (RUSTSEC-2025-0141). Any change to an attach message's shape bumps `Hello::WIRE`, so a client and
  server from different builds refuse each other with a message saying how to restart, instead of
  stalling on a frame they can't decode (2026-10-27).
- **No `skip_serializing_if` on types in the attach stream** (2026-10-25). postcard is not
  self-describing; an omitted field breaks decoding and the server drops the client.
- **Keys reach the pane without the session lock, and CPU or blocking work runs in
  `spawn_blocking`** (2026-10-26). In the 20-pane pass, rendering, watchers and the persister on
  tokio workers delayed keystroke tasks queued behind them (debug p99 1.5 ms → 0.26 ms after the
  fix).
- **The window follows the client that resized last** (2026-10-24), as tmux's `window-size latest`;
  when it detaches, the most recent remaining client's size wins.
- **Nesting is refused** (2026-10-23). `monarch` inside a pane would attach to itself and loop every
  key back into its own pane.

## Sidebar

- **Folding never hides what needs you** (2026-12-02). A folded project keeps the focused pane and
  every agent that is blocked, failed or done; folded sub-agents keep the blocked and failed ones.
  Folding is for quieting work that is going fine, and Monarch is attention-first. Folds are the
  client's own, like the sidebar's width and scroll, so two clients can fold differently and
  nothing goes over the wire but the two new actions.

## Agent state

- **Work left running at a turn's end is its own state, Background, not Done** (2026-12-02).
  Claude Code's Stop lists `background_tasks`; with any listed, the pane shows `◐` in a quiet
  working colour, stays out of the inbox and `agent wait`, and its stopwatch holds until the woken
  turn resumes it. The list is authoritative, so there's no screen capture as first planned. A
  state, rather than a count beside Done, keeps the inbox, waits and colours one `match` each. The
  cost: a turn that leaves a server running (`npm run dev`) sits in Background until the next
  prompt instead of asking for you.

- **Hooks are authoritative; OSC notifications, then screen manifests, then quiescence follow**
  (2026-10-23). Hooks are precise and cheap; the others cover agents without hooks.
- **Vendor Herdr's detection manifests unmodified, with attribution** (2026-10-25). Twenty-two
  agents are detected on day one. Upstream risks found while writing fixtures are kept, not
  patched: Qwen's composer rule expects a line starting with `>`; Muse's and Hermes's working rules
  outrank their approval rules.
- **Agents are data in a registry, not an enum** (2026-11-30, user's ask: work for many agents, not
  just Claude Code and Codex). Each agent is a TOML definition bundled into the binary
  (`monarch-core/agents/<id>.toml`: name, icon, launch, resume, quick answers) and named by an
  `AgentId` string; `[agents.<id>]` in the user's config layers on top. An enum needed code for
  every agent; data lets one ship as a file and lets users add their own. The definitions sit
  beside, not inside, the vendored manifests, which stay unmodified; one names its manifest by id.
  The server owns the registry (it launches, resumes and detects) and will send clients the list.
- **Each agent says how it takes a first prompt; Amp starts fresh** (2026-12-01). Ask appended the
  prompt as the last argument, which OpenCode reads as a project path and Gemini CLI documents
  `-i` for, so `prompt_args` (`{prompt}`) says how; empty means none, and ask doesn't offer that
  agent rather than typing into its pane after launch (racy). Agents that choose their own session
  ids and have no hooks yet resume their directory's latest session (`--continue`, `--resume
  latest`), close enough with a pane per worktree; Amp documents neither a launch prompt nor a
  latest-thread resume, so it starts a new thread. Icon colours stay theme tokens (one per bundled
  agent, overridable) and are fixed mid-tone hues that read on dark and light themes alike.
- **`[agents.<id>]` is a partial overlay, and the agents in effect are process-wide** (2026-12-01).
  A table used to replace the built-in config whole, so setting `args` alone dropped the command;
  now each field given replaces the bundled one's (quick answers merge by key), a new id with a
  `command` adds an agent, and `enabled = false` hides one from the pickers but keeps it recognised.
  Icons and names are looked up from many places (sidebar rows, notices, `--agent` parsing), so
  the registry the config makes is installed once per process (`AgentRegistry::set_current`: the
  CLI before parsing arguments, the client on every reload) rather than threaded through every
  call; the server reads it once at start, as it does the rest of its config. Agent colours stay
  theme tokens for bundled agents, with `color` for one of the user's.
- **The server decides which agents are installed** (2026-12-01). Pickers list only agents whose
  command is on a `PATH`; the server's (or `[terminal].env`'s) is the one that matters, since it
  starts the panes and a client may run elsewhere. It checks once at start and sends the list on
  attach (`ServerMsg::Agents`, wire 27) rather than on every picker open; installing an agent
  then needs a server restart, as config changes to agents already do. Until a client hears, it
  offers every agent.
- **Other agents' hooks are translated into Claude Code's payload, not given their own mapping**
  (2026-12-01). One mapping from events to states stays the source of truth; each agent gets a
  small dialect (`hook_dialect.rs`) that renames its events and tools and drops what isn't the
  user's business. Copilot CLI's PascalCase events already send Claude Code's fields, so it needs
  only a filter (no `shell_completed` notices) and a hooks file of Monarch's own
  (`~/.copilot/hooks/monarch.json`, so a mistake there can't disable the user's other hooks).
  Gemini CLI's `settings.json` takes Claude Code's hooks shape (timeouts in ms), and its hooks
  always print `{}`, because Gemini shows a hook's stderr when stdout is empty. OpenCode 2 and Amp
  only offer TypeScript plugins, and Cursor's CLI doesn't reliably load user-level hooks or send
  a stop or permission event, so their screens stay the source for now.
- **OpenCode reports through a plugin Monarch writes, placed by directory unless it runs
  privately** (2026-12-02). OpenCode 2 has no command hooks, only plugins, and runs them in one
  background service that inherits the environment of whichever pane started it (seen holding
  `MONARCH_PANE=p7`). The plugin trusts the pane's environment only in a `--standalone` pane's
  private server (`serve --stdio`). Elsewhere it drops it, and the server places each report as it
  does Codex's. The plugin passes raw events, and `monarch hook opencode` maps them, so the mapping
  is Rust with tests. Launching OpenCode `--standalone` by default would place reports exactly, but
  it changes how OpenCode runs, so it stays a one-line opt-in.
- **Codex hook reports carry no pane; the server places them** (2026-10-24). Codex runs hooks in one
  shared `codex app-server` whose environment belongs to whichever pane started it, so `monarch
  hook codex` offers the report to every session, which matches it by session id, then by a `codex`
  foreground process in the reported directory.
- **A seen Done becomes Finished, not Idle** (2026-10-30). Focusing a finished agent used to lose the
  fact that it had finished.
- **The sidebar stopwatch counts working time only** (2026-11-06). It pauses while the agent waits on
  the user and freezes when the turn ends; the inbox shows the wait instead.
- **Sub-agent rows stay until the user's next prompt** (2026-11-14). Prompts the agent sends itself
  (a sub-agent's or teammate's report) don't count, and a turn's end marks rows done rather than
  dropping them, because Claude's `background_tasks` list teammates under ids that are not their
  `agent_id`s.

- **A new agent gets the ask as its first argument, not typed in** (2026-11-22). Claude Code and
  Codex both take a prompt as their last argument and start their first turn with it. Typing it
  into the pane would mean waiting for the agent's prompt to appear and racing its start-up
  (trust dialogs, updates), and the same race would come back for every agent kind added later.
  The argument is only part of the first launch: restore rebuilds an agent's command from its
  config and resumes the conversation, so the prompt is never sent twice.
- **Queued prompts ride on the agent's status and are dropped by text** (2026-11-22).
  `AgentStatus.queued` reaches the sidebar, the agent info and `monarch agent explain` through the
  `Agent` message, the layout and the explanation that already carry the status, rather than a
  new message kept in step with all three. A drop names the prompt's text, not its position: a
  prompt typed in between the client listing the queue and the drop arriving would shift every
  index, and the client would drop the wrong one.
- **Asked agents start in a worktree only when you choose it** (2026-11-22). Beside the pane stays
  the default, and `^t` in the composer switches the start rows to worktrees, rather than doubling
  them (a short list) or making worktrees the default (the user's call: most asks are quick). The
  branch is suggested from the ask and shown in the `prefix N` form to edit, since a name made up
  silently is hard to find again. Several agents get a worktree each (`-claude`, `-codex`):
  sharing one would put two agents on the same files.
- **A screen selection is quoted as a file only when every line matches in exactly one place**
  (2026-11-27). The server runs `git grep -F` for the longest line, then checks each hit against
  every selected line (a line-number or diff gutter allowed before it, the first and last of several
  lines allowed to be partial). A single line must be whole, so selected output that happens to
  quote a string literal isn't sent as that code. Two matches, or no line of six characters or more,
  falls back to "from pane N". A wrong `path:lines` misleads the agent; the fallback only costs it a
  search. The lookup runs on the server before the composer opens, not afterwards, so the title
  never changes while you type.

## Persistence

- **Restore re-runs only what is safe** (2026-10-23). A shell comes back as a shell in its directory;
  any other command comes back as a shell there, never re-run, under a notice naming what ran.
- **Claude Code panes start with `--session-id <uuid>` and resume with `--resume <uuid>`; Codex
  resumes by the session id its hooks report, else `codex resume` (its picker), never `--last`**
  (2026-10-23). `--last` could take another pane's session in the same directory. A Claude pane
  never prompted restarts with the same id, since it has no conversation to resume (2026-10-25).
- **Working directories come from `sysinfo`** (2026-10-23). `libproc`'s `pidcwd` is unimplemented on
  macOS and it needs bindgen.
- **The persister stops before the state file is deleted** (2026-10-27). Aborting it could not stop
  a save already under way, which wrote back the file of a session the user had ended.

## Worktrees and review

- **The project picker finds repositories without panes in `[projects].roots`** (2026-12-03, the
  user's choice over remembering repositories the session has used). Only folders directly inside
  a root count, so a scan never wanders through a home directory. Roots are a client setting sent
  with the list request, like `worktree_root`, so a config reload applies at once. Those
  repositories get `git worktree list` but not `git status`, so a root with dozens of them still
  opens the picker quickly. `monarch setup` asks for roots once, at a terminal, and writes the
  answer (even none) so it doesn't ask again.

- **Review diffs are highlighted per hunk side, on the server** (2026-11-22). Each hunk's context
  and added lines are highlighted together as the new code, and its context and removed lines as
  the old, so tree-sitter sees whole statements. Highlighting lines one by one was the other
  choice, but it loses strings and comments that span lines. The server sends the spans with the
  diff, as the viewer's are sent (the client stays free of grammars). Added and removed rows keep
  their meaning through a background tint blended from the theme's `popup` and `added`/`removed`
  tokens, not new colour tokens.
- **The file viewer highlights with tree-sitter, in its own crate** (2026-11-21). `syntect` was the
  other choice, but it only parses through `bincode` 1.x, which is unmaintained, and the user's
  rule is maintained dependencies only. tree-sitter's highlighter and the official grammars are
  maintained and MIT-licensed. The grammars are C compiled at build time (no Zig). Highlighting
  lives in `monarch-syntax`, with no IO and no colours, so its build dependencies stay in one place
  and the review can reuse it. The server reads and highlights off the async runtime and sends
  `SyntaxToken` runs, and the client colours them from the theme.

- **Git runs as the `git` command, not libgit2** (2026-10-23). Fewer build dependencies, and it
  honours the user's git configuration.
- **No fetch before creating a worktree** (2026-11-19). It would put a network round trip in every
  new worktree; a branch only on a remote is checked out tracking it, and the guide says to fetch
  first for one pushed since.
- **Removing a worktree never forces and keeps the branch** (2026-10-25). A dirty worktree is
  refused with the reason.
- **The editor runs as `/bin/sh -c '<editor> "$@"'`** (2026-10-25), as git runs `$EDITOR`, so
  `code --wait` works and the path is never shell text.

## Configuration

- **A bad setting is a warning, never a crash or lost keys** (2026-10-25). An unknown key, preset or
  colour falls back to the default and says so at attach, on reload and in `monarch config check`.
- **`terminal.env` cannot override `TERM` or `TERM_PROGRAM`** (2026-11-06). Monarch's own variables
  are set after the user's.
- **`monarch setup` and `monarch doctor` draw in the theme, with hand-written escapes**
  (2026-12-01, user's ask for more pizzazz). Both open with a header, group their lines (doctor
  by section, setup by agent, each led by the agent's icon in its colour) and end in a tally.
  Colours come from the config's theme tokens, as in the TUI, at 24-bit or 256 colours. Output
  is plain when piped, under `NO_COLOR` or on `TERM=dumb`. A dozen lines of SGR didn't justify
  a colour crate; `paint/` holds them.

## Delivery

- **Package `monarch-mux`, binary `monarch`; crates `monarch-mux-*` with `[lib] name` kept as
  `monarch_core` etc.** (2026-10-23). `monarch` and `monarch-core` were taken on crates.io.
- **Licence MIT OR Apache-2.0** (2026-10-23). The Rust convention, and it makes vendoring Herdr's
  Apache-2.0 manifests clean.
- **Trunk-based, release only by merging release-plz's PR** (2026-10-23). `main` is protected and
  squash-only; PR titles are conventional commits. Releases happen only on the user's explicit ask;
  crates.io publishing stays off (`git_only`).
- **The README tells Homebrew users to tap and trust first** (2026-11-06). Homebrew 7 refuses
  untrusted taps, and a bare `brew install monarch` installs an unrelated cask.
- **README images come from the real binary** (2026-11-05). `scripts/capture_readme.py` drives it in
  a PTY with scripted agents reporting through the real hook path; the captions say what was
  scripted or added.
