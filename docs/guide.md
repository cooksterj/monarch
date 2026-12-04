# Monarch user guide

Monarch runs your shells and coding agents (Claude Code, Codex, Gemini CLI, OpenCode, Cursor, GitHub Copilot, Amp) in panes inside the terminal you
already use, keeps them running when you detach, and shows at a glance which agents are working,
which are waiting on you, and which have finished.

What runs inside a pane behaves as it would in a bare terminal. Monarch never takes a key, mouse
gesture or paste away from a program without the prefix first.

- [Getting started](#getting-started)
- [The screen](#the-screen)
- [Panes, tabs and layout](#panes-tabs-and-layout)
- [Agents](#agents)
- [Projects and worktrees](#projects-and-worktrees)
- [Copy mode and the mouse](#copy-mode-and-the-mouse)
- [Sessions, detaching and restore](#sessions-detaching-and-restore)
- [Keys](#keys)
- [Configuration](#configuration)
- [Agents driving Monarch](#agents-driving-monarch)
- [Troubleshooting](#troubleshooting)

## Getting started

Install it with Homebrew, the shell installer or from source (see the [README](../README.md#install)), then:

```sh
monarch setup    # once: let Claude Code, Codex, Gemini CLI, Copilot and OpenCode report their state,
                 # and choose the folders whose repositories the project picker lists
monarch doctor   # check everything is in place
monarch          # attach to the session named main, starting it if needed
monarch concept  # or to a session of your own: here, concept
```

The first time you attach, a welcome screen shows the few keys you need. Any key closes it. It is
in the command palette (`prefix :`, then `welcome`) if you want it again.

Everything starts with the **prefix**, `Ctrl-b` by default. Press it, let go, then press the key
for the action. Wait a moment after the prefix and a pop-up lists every key you can press next.
`prefix ?` opens the full help page, built from your own keymap.

## The screen

- **Sidebar** (left): every pane, grouped by git repository and worktree, each with its agent's
  state. After each branch, a badge says how the checkout differs (nothing when it is clean
  and in step with its upstream):

  | Badge | Colour | Meaning |
  |---|---|---|
  | `+12` | green | lines added since the last commit, staged or not |
  | `−4` | red | lines removed |
  | `?2` | dim | new files git doesn't track yet (their lines aren't in `+`) |
  | `↑2` | accent | commits to push |
  | `↓1` | amber | commits to pull; with `↑` too, the branch has diverged |

  `prefix t` toggles the sidebar; it hides itself when the terminal is narrower than
  `ui.sidebar_min_columns`. Repositories are listed alphabetically (then by branch), with panes
  outside any repository last under `Scratch`. Click a row to focus that pane. When there are
  more panes than fit, the wheel over the sidebar scrolls it, a thumb on its right edge shows
  where you are, and focusing a pane whose row is out of sight brings it into view.

  **Folding.** Click a project's heading, or press `prefix T` for the focused pane's project, to
  fold it to `▸ project (3)`: it hides its rows except the focused pane and any agent that needs
  you (blocked, failed or done), so nothing waiting on you is folded away. A pane's sub-agents
  fold the same way (`fold-subagents` in the command palette) to the ones waiting on you and a
  line `└ 4 sub-agents folded`; click that line to unfold them. Folds belong to your client and
  last until it detaches.
- **Panes**: the rest of the screen, split as you like.
- **Status line** (bottom): the session, its tabs, whether Monarch or the program has the mouse,
  and a key hint. After the prefix it shows that Monarch is waiting for the next key.

## Panes, tabs and layout

| Keys after the prefix | Action |
|---|---|
| `%` or `\|` | split right |
| `"` or `-` | split down |
| `h j k l` or arrows | focus the pane in that direction |
| `o` | focus the next pane |
| `g` or `w` | go to a pane by name (a searchable list). With nothing typed, `b`, `w`, `i` or `d` narrows it to blocked, working, idle or done agents; the same key again, or Backspace, widens it |
| `H J K L` | move the divider that way |
| `=` | make the panes equal |
| `z` | zoom the focused pane (again to unzoom) |
| `{` `}` | swap with the previous / next pane |
| `x` | close the pane |
| `c` | new tab |
| `!` | break the pane out of its split into a tab of its own (it keeps its name) |
| `&` | close the tab: ends every pane's program in it |
| `n` `p` | next / previous tab |
| `1`–`9` | go to that tab |
| `,` | rename the tab. A tab with one pane shows the name in the sidebar too; in a split tab each pane keeps its own name until you name it with `.`. A blank name gives back the automatic one (the program's) |
| `.` | rename the focused pane, so the panes of a split tab can be told apart; a pane's own name wins over its tab's, and a blank name gives the automatic one back |

From a shell, `monarch tab rename api` names the tab it runs in (outside Monarch: the tab shown),
`--tab 2` names another, and `monarch tab rename ""` gives the automatic name back.

Focus and resize keys repeat: within half a second (`keys.repeat_ms`) you can press them again
without the prefix, so `prefix L L L` grows a pane three steps.

## Agents

Each pane running an agent shows its state in the sidebar and the inbox:

| Glyph | State | Meaning |
|---|---|---|
| `●` | Working | busy on your last request |
| `◆` | Blocked | waiting for you: a permission prompt or a question |
| `○` | Idle | ready for a new request |
| `✓` | Done | finished a turn you haven't looked at yet: bright green, and listed in the inbox |
| `✓` | Finished | a Done you've since focused: soft green, no longer asking for you |
| `◐` | Background | ended its turn with shells or sub-agents still running, and will pick up when they finish: not in the inbox, and its stopwatch holds until it does |
| `✗` | Error | the turn failed |
| `■` | Exited | the agent's process ended |
| `$` | (none) | a plain shell |

At the right of each agent's row is a stopwatch of the turn's working time: `42s`, then `3m`,
`2h`, `1d`. It runs while the agent works, holds while the agent waits on you for a permission
or an answer, runs on once you reply, and stops when the turn ends, staying there while the
agent rests. How long a prompt has been waiting on you is the inbox's job (below). A turn that
ends in the pane you are looking at is Finished at once rather than Done.

After the state, an agent's icon says which agent it is, each in its own colour (the theme token
named after it): `✻` Claude Code (terracotta), `⌬` Codex (your theme's text colour), `✦` Gemini CLI
(blue), `⊡` OpenCode (teal), `⬡` Cursor (violet), `⧉` GitHub Copilot (pink) and `⋀` Amp (lime).
The tab bar shows the
icon of each tab's focused pane, so `1 ✻ api` is a Claude tab even after you rename it.

**Sub-agents.** When Claude Code starts a sub-agent (the Agent tool) or an in-process teammate,
or Codex starts one with `spawn_agent`, it gets a row under its parent, indented: `├ ● Explore  Grep TODO`, `└` for the last. The row is
named by the task it was given (its kind if there is none) and its glyph animates as the
parent's does. Its tool calls go on its own row, not the parent's. A sub-agent waiting on you
blocks the parent too, with the question first on the parent's line
(`Allow Bash cargo test? · Explore`), so it appears in the inbox and `prefix Tab` finds it.
Finished rows (`✓`) stay until you type the next prompt; ones still running in the background
stay until they end. This needs the `SubagentStart` and `SubagentStop` hooks, which
`monarch setup` installs. If your rows never leave Working, re-run it: older releases didn't
install them (Codex then asks you to trust the new hooks in `/hooks`).

States come from, in order of trust: the agent's own **hooks** (installed by `monarch setup`
for Claude Code, Codex, Gemini CLI and GitHub Copilot, and as a plugin for OpenCode; Cursor and
Amp have none Monarch can use yet),
terminal **notifications** the agent sends, and its **screen**, read with detection rules for
about twenty agents. `monarch agent explain` shows each pane's state and where it came from.

OpenCode normally runs every window's sessions in one shared background service, so Monarch's
plugin can't tell which pane a session is in. Monarch matches it to the OpenCode pane working in
the same directory. Two OpenCode panes in one directory can be told apart only after each has
started a session; for an exact match from the start, run OpenCode privately per pane:
`[agents.opencode] args = ["--standalone"]`. After `monarch setup`, restart the service once
(`opencode service restart`) so it loads the plugin.

**Start an agent** with `prefix A`: choose one of the agents above with ↑↓ (each row shows the
command `agents.<id>.command` runs) and it opens in a new tab in the focused pane's directory, as
`prefix c` opens a shell. Type a question first and it is the agent's first prompt; Enter alone
starts it with none. An agent whose `prompt_args` is empty (Amp) says "no first prompt" and
starts only without one. `prefix A`, `prefix N` and ask offer only the agents installed where
the server runs (their command found on its `PATH`, checked when it starts; `monarch doctor`
lists them), and not those turned off with `enabled = false`. For a new worktree use `prefix N` (below); for a new session,
`monarch attach -s work --agent claude`.

**The inbox**, `prefix a`, lists every agent waiting on you with the question it asked or the
last thing it said, and at the right its state and how long it has waited (`blocked 3m`), or
for a finished turn how long it worked (`done in 45s`). Blocked agents come first, then errors,
then done; within each, the one that has been so longest is at the top. Move with `j`/`k` or the arrows; `Enter` jumps to that pane. Any other letter
or digit answers that agent without leaving the inbox. `y` and `n` are translated for the agent
on that row: Claude Code, Gemini CLI and GitHub Copilot get `1` and Esc, Codex and Cursor `y` and
`n`, OpenCode Enter and Esc, as `[agents.<id>].quick_answers` says (Amp has none yet: its keys go
as typed). Every other key is typed as it is, so `2` still picks a
prompt's second option. The status line says what was sent.

**`prefix Tab`** jumps straight to the next blocked agent.

**Ask an agent**, `prefix e`: select text with the mouse (code in `vim`, a stack trace, a log),
press `prefix e`, type what you want and press `Enter`. Every pane running an agent is listed:
ones that can take a prompt now first, then those in the selection's checkout (`here`). `Tab` or
the arrows choose another. Your words and the selection, quoted as a code block, are typed into
that agent's pane as one paste and submitted. Monarch only types into an agent at its prompt
(idle, done or failed): a working agent would get it mid-turn, and a blocked one would take it as
the answer to its question. Ask one of those and the prompt is queued instead: the server types
it in as soon as the agent is back at its prompt (after its turn, or after you answer it). Several
prompts for one agent go one per turn, oldest first. The agent's sidebar row counts what waits
(`+2`, before its age), and its agent info (`prefix i`) lists the prompts: press `1`–`9` there to
drop one before it is typed in. An agent that has exited is refused. With nothing
selected, `prefix e` sends just your words. `a` does the same from copy mode (on its selection)
and from the review (on the hunk shown).

Below the running agents the list offers `+ new Claude Code`, `+ new Codex` and so on for each
agent, then `+ new each agent`: they start beside the pane you asked from, in its directory, each
given your words and the quote as its first message. Amp isn't offered: it can't be given a first
prompt on its command line. With no agent running these are the only rows, so `Enter` starts
Claude Code with the prompt. A restored agent resumes its conversation, so the first prompt is
never sent again.

`Ctrl-t` in the composer switches those rows to start each agent in a **new worktree** instead
(and back): Enter then opens the new-worktree form with a branch named from your words
(`ask/why-is-it-slow`), ready to edit. Enter there makes the worktree and starts the agent in a
new tab, asked your prompt. `+ new each agent` makes one worktree each, their branches ending
`-claude`, `-codex` and so on, so they never touch each other's files. Beside the pane stays the
default each time the composer opens.

**Why does it say Working?** `prefix i` opens the agent info for the focused pane: its state,
how long it has been there and which signal set it (hooks, a notification, its screen, or
Monarch launching it); what its screen shows to the detection rules now, with the rule that
fired; the last few states it entered, oldest first, each with its signal and activity; and
every rule of its manifest, `▶` the winner and `✓` other matches, with the end of the text a
matched rule read. Prompts queued for it are listed under its status, next first; `1`–`9` drops
that one. It follows the agent while open: each change of state asks the server again,
and `r` asks by hand. `↑` `↓` scroll; `Esc`, `q` or `i` closes. `monarch agent explain p3` prints
the same from a shell.

## Projects and worktrees

Monarch groups panes by the repository and worktree of their working directory; there is
nothing to set up.

**A new worktree**, `prefix N`: type a branch name, choose shell or an agent with `Tab`
or `←` `→`, and press `Enter`. Monarch checks the branch out in a new worktree and opens a tab
there. A branch only on a remote (say `origin/feat-x`, pushed by someone else) is checked out
tracking it, as `git switch feat-x` would; Monarch doesn't fetch, so run `git fetch` first for a
branch pushed since. A branch nowhere yet is made from the current commit. Worktrees go beside the
repository as `<repo>-worktrees/<branch>`, or under `projects.worktree_root`. From a shell:

```sh
monarch new feat/parser --agent claude      # --base main to branch from elsewhere
```

Run inside Monarch, the tab just appears; outside, it attaches.

**Projects**, `prefix s`: every worktree of every repository open in the session, then every
repository directly inside the folders in `projects.roots`, even with no pane open. `Enter` opens
one (focusing its pane, or opening a tab there); `Ctrl-x` twice removes a worktree. `monarch setup`
asks for those folders the first time, suggesting ones that hold repositories; set them any time
with `monarch setup --project-roots ~/src,~/work` (`-` for none) or in the config:

```toml
[projects]
roots = ["~/src", "~/work"]
```

**Review**, `prefix v`: the focused pane's uncommitted changes, file by file with a diff
highlighted as code (added and removed lines on a green or red tint). When the pane runs an agent, `c` writes a note on the hunk at the top of the diff and
sends it to that agent: the file, the hunk header, your words, and the hunk itself quoted as a
diff, typed into the pane as one paste and submitted. The review stays open, so you can keep
reading and send the next one. Move the hunk you mean to the top with `[` and `]`, or a line at
a time with `Ctrl-e` and `Ctrl-y`.

| Keys | Action |
|---|---|
| `j` `k` `Tab` | next / previous file |
| `Space` `PgDn` `Ctrl-d` | scroll down |
| `b` `PgUp` `Ctrl-u` | scroll up |
| `Ctrl-e` `Ctrl-y` | scroll one line |
| `[` `]` | previous / next hunk |
| `g` `G` | top / bottom |
| `c` | note on the hunk shown, sent to the pane's agent |
| `a` | ask any agent about the hunk shown |
| `r` | refresh |
| `e` or `Enter` | open the file in `$EDITOR`, zoomed over the pane |
| `q` or `Esc` | close |

**View a file**, `prefix f`: search the focused pane's checkout by path (tracked and untracked
files, not ignored ones) and press `Enter`. The file opens over the pane you opened it from, so in a split the agent beside it stays in view
while you ask it about the code (a pane narrower than 30 columns gets the whole area instead), with line numbers and
syntax highlighting in the theme's colours: Rust, Python, JavaScript, TypeScript (and TSX), Go,
C, Bash, JSON, TOML and YAML; other files show as plain text. Select lines with `V` and press `a`
to ask an agent about them: the prompt names the file and lines (`src/pane_io.rs:42-58`) and
quotes them in a code block tagged with the language. Without a selection, `a` asks about the
cursor's line. Files larger than 2 MB or 20,000 lines are cut short (the title says so); binary
files and paths outside the checkout are refused.

With a file name selected on screen (double-click `src/main.rs` in `ls` or an agent's
`src/main.rs:42`), `prefix f` opens that file straight away, at line 42 when the name has one.
The name is found from the pane's current directory. If it names no file, the picker opens
already searching for it.

From the shell, `monarch view <file>` (or `<file>:42`, to open at line 42) opens the same viewer over the pane you type it in, with
the path taken from your current directory (`alias v='monarch view'` makes it a highlighted
`cat`). It opens any file you can read, inside the checkout or not. Files outside it are named
by their full path, and `e` only edits files in the checkout.

| Keys | Action |
|---|---|
| `j` `k`, arrows | move a line (`5j` five) |
| `Ctrl-d` `Ctrl-u` | half a page |
| `Space` `b`, `PgDn` `PgUp` | a page |
| `g` `G` | top / bottom; `42G` line 42 |
| `/` | find text (any case, unless you type a capital); `n` `N` next / previous, wrapping |
| `h` `l`, `←` `→` | scroll sideways, for long lines; `0` back to the start |
| `V` or `v` | select lines (again to stop) |
| `a` | ask an agent about the selection, or the cursor's line |
| `y` | copy the selection, or the cursor's line |
| `e` | open the file in `$EDITOR` at the first selected line (or the cursor's), zoomed over the pane |
| `prefix e` | ask an agent about the selection, as `a` does |
| `Esc` | clear the selection, then close; `q` closes |

The prefix works in the viewer: `prefix e` asks about the selected lines, the prefix twice is the
viewer's own `Ctrl-b` (page up), moving the focus (`prefix` and an arrow, `o`) leaves the viewer
open on its pane, and any other command closes the viewer, then runs. Click another pane, or move
to it, and your keys go there while the viewer stays up; come back and they go to the viewer
again. `e` passes
the line as `+42 file` (vi, nano, emacs, micro) or `file:42` (helix, Sublime, Zed; `-g` for VS Code).

## Copy mode and the mouse

**Mouse.** Click focuses a pane. Drag selects text and copies it when you let go;
double-click selects a word and triple-click a line. The wheel scrolls the pane's history.
Drag a divider between panes to resize them, and the sidebar's right edge to make it wider or
narrower (until the config is read again, which restores `ui.sidebar_width`).
Right-click opens a pane and tab menu. When the program in the pane uses the mouse itself (vim,
htop), clicks go to it; hold Shift to select anyway. `prefix m` turns Monarch's mouse handling off
and on, leaving selection to your terminal. With `ui.mouse = "pane"`, Monarch only takes the mouse
while the focused program asks for it.

Copying uses OSC 52, which works over SSH; your terminal may need clipboard access enabled.

**Copy mode**, `prefix [`, moves a cursor through the pane and its history with vi keys:

| Keys | Action |
|---|---|
| `h j k l`, arrows | move |
| `w b e` | by word |
| `0` `^` `$`, `Home` `End` | start, first character, end of line |
| `H M L` | top, middle, bottom of the screen |
| `Ctrl-d` `Ctrl-u` | half a page |
| `Ctrl-f` `Ctrl-b`, `PgDn` `PgUp` | a page |
| `g` `G` | top of history / bottom |
| `v` or `Space`, `V`, `Ctrl-v` | select characters, lines, a block |
| `y` or `Enter` | copy the selection and leave |
| `a` | ask an agent about the selection, and leave |
| `/` `?`, then `n` `N` | search down / up, repeat |
| `q`, `Ctrl-c`, `Esc` | leave (`Esc` first clears a selection) |

## Sessions, detaching and restore

A session is one server holding tabs and panes. It keeps running when you detach (`prefix d`) or
close the terminal; `monarch` attaches again, from anywhere, over SSH too. Two terminals can be
attached at once.

- `prefix S` lists sessions; pick one to switch, or type a new name to start it.
- `monarch work` attaches to (or starts) the session `work`. A name that is also a command
  needs the long form, `monarch attach -s ls`, and so does a name one letter away from a command
  (`monarch doctr` asks whether you meant `doctor` rather than starting a session).
- `monarch ls` lists running sessions; `monarch kill work` ends one for good.

Monarch saves each session's layout as it changes. If the server dies (a crash, a reboot,
`kill -9`), the next `monarch` brings back the tabs, splits and each pane's working directory,
and resumes the conversations of agents it started (`--agent`, `monarch new --agent`, `prefix N`):
Claude Code with `claude --resume`, Codex with `codex resume` (its own picker if Codex's hooks
never reported a session id), Gemini CLI with `--resume latest`, OpenCode, Cursor and GitHub
Copilot with `--continue` (each the latest session in that directory). Amp starts a new thread. An agent you started by hand comes back as a shell in the same
directory. Running programs and their screens can't survive the server, as with tmux.
`monarch kill` is the way to end a session without it coming back.

## Keys

`monarch keys` prints every binding. Besides the keys above:

| Keys after the prefix | Action |
|---|---|
| `a` | inbox |
| `Tab` | next blocked agent |
| `i` | agent info: why the focused pane's agent is in its state |
| `A` | launch an agent in a new tab |
| `e` | ask an agent about the selection |
| `N` | new worktree |
| `s` | projects |
| `S` | sessions |
| `v` | review |
| `f` | view a file, highlighted |
| `:` | command palette: every action by name |
| `?` | help |
| `[` | copy mode |
| `d` | detach |
| `m` | mouse on / off |
| `t` | sidebar on / off |
| `T` | fold or unfold the focused pane's project in the sidebar |
| `R` | reload the config |

In every pop-up: type to search; `↑` `↓`, `Tab` or `Ctrl-n` `Ctrl-p` move; `Enter` chooses;
`Esc`, `Ctrl-c` or `Ctrl-g` closes; `Ctrl-w` and `Ctrl-u` delete a word or the whole query.

**Presets.** `keys.preset` picks `monarch` (the default, above), `tmux` (tmux's own defaults,
tabs numbered from 0) or `herdr`.

**Rebinding.** Bindings in `[keys.bind]` are laid over the preset; an action name binds a key,
`"none"` removes one. Action names are in `monarch keys` and the help page.

```toml
[keys]
prefix = "ctrl+a"          # any single control key

[keys.bind]
"v" = "split-right"
"x" = "none"               # no accidental closes
```

## Configuration

The file is `~/.config/monarch/config.toml` (`MONARCH_CONFIG` overrides it; `monarch config path`
prints it). It is optional: `monarch config default` prints every setting with its default.
Changes apply when you save; `prefix R` reloads by hand. A bad value is reported and its default
used, never a crash. `monarch config check` validates the file and flags unknown keys. The
settings a server reads when it starts panes (`[agents.*]`, `[terminal]`, `session.resume_agents`)
take effect for the next session you start; a running server keeps the values it started with.

| Setting | Default | Meaning |
|---|---|---|
| `keys.prefix` | `"ctrl+b"` | the prefix |
| `keys.preset` | `"monarch"` | `monarch`, `tmux` or `herdr` |
| `keys.repeat_ms` | `500` | how long repeatable keys work without the prefix |
| `keys.which_key_delay_ms` | `300` | delay before the key pop-up appears |
| `keys.bind` | | your own bindings, as above |
| `ui.sidebar` | `true` | show the sidebar |
| `ui.sidebar_width` | `32` | its width in columns |
| `ui.sidebar_min_columns` | `100` | hide it in terminals narrower than this |
| `ui.mouse` | `"auto"` | `auto`, or `pane` to take the mouse only when the program wants it |
| `ui.window_title` | `"{title} — monarch:{session}"` | your terminal's title; `{session}`, `{pane}`, `{title}` expand |
| `ui.animations` | `true` | animate state glyphs |
| `terminal.shell` | `$SHELL` | shell for new panes |
| `terminal.scrollback` | `10000` | history lines per shell pane |
| `terminal.agent_scrollback` | `5000` | history lines per pane Monarch started as an agent (they redraw a lot) |
| `terminal.env` | `{}` | extra environment for every pane, e.g. `{ EDITOR = "nvim" }`; Monarch's own variables (`TERM`, `TERM_PROGRAM`, `MONARCH_*`) always win |
| `session.default_name` | `"main"` | the session `monarch` attaches to |
| `session.resume_agents` | `true` | restore relaunches agents; off, their panes come back as shells in the same directory |
| `projects.worktree_root` | beside the repo | where new worktrees go |
| `projects.roots` | `[]` | folders whose git repositories the project picker lists even with no pane open (only those directly inside); `~/` is your home |
| `agents.<id>.command` | `claude`, `codex`, `gemini`, `opencode`, `cursor-agent`, `copilot`, `amp` | the program `--agent`, `monarch new --agent`, `prefix A` and `prefix N` run; a wrapper script works and is recognised by name |
| `agents.<id>.args` | `["--session-id", "{session_id}"]` / `[]` | its arguments for a new session; `{session_id}` makes Monarch choose a UUID so the pane can be resumed |
| `agents.<id>.resume_args` | `["--resume", "{session_id}"]` / `["resume", "{session_id}"]` | arguments to resume after a restart; an argument naming `{session_id}` is left out when no id is known (Codex before its hooks report one); empty means start a new session instead |
| `agents.<id>.quick_answers` | `y`/`n` per agent | what an inbox key sends to that agent's pane, e.g. `y = "1"`; added to the bundled ones key by key |
| `agents.<id>.prompt_args` | `["{prompt}"]`; `["-i", "{prompt}"]` for Gemini and Copilot, `["--prompt", "{prompt}"]` for OpenCode, `[]` for Amp | how a new agent from ask is handed its first prompt; empty means it can't be, and ask doesn't offer it |
| `agents.<id>.enabled` | `true` | `false` leaves the agent out of `prefix A`, `prefix N` and ask; a pane running it by hand is still recognised |
| `agents.<id>.name` | its name | how pickers and notices call it |
| `agents.<id>.icon` | its icon (`▸` for your own) | one character, shown in the sidebar and tab bar |
| `agents.<id>.color` | its theme token | the icon's colour, `"#rrggbb"` |

An `[agents.<id>]` table changes only what it names; everything else stays as bundled. To add a
default flag to Claude Code, keep the placeholder:

```toml
[agents.claude]
args = ["--model", "opus", "--session-id", "{session_id}"]

[agents.amp]
enabled = false            # never offered
```

A table with a new id adds your own agent; it needs a `command`, and the rest is optional:

```toml
[agents.aider]
name = "Aider"
command = "aider"
icon = "◇"
color = "#14b8a6"
prompt_args = ["--message", "{prompt}"]
```

Ids are lowercase letters, digits, `-` and `_`. A table for a new id without a `command` is
reported and ignored, as is an empty `command` for a bundled agent (its own is used) and a colour
that isn't `#rrggbb`. Changes apply to new panes when the config is reloaded; the server reads
the agents when it starts.

### Themes

Monarch colours only its own chrome; programs in panes keep their colours. By default the theme
follows your terminal's background: `monarch-dark` or `monarch-light`. The built-ins are
`monarch-dark`, `monarch-light`, `catppuccin-mocha`, `catppuccin-latte`, `tokyonight-night`,
`tokyonight-day`, `gruvbox-dark` and `gruvbox-light`.

```toml
[theme]
auto_switch = true            # choose `dark` or `light` from the terminal's background
dark = "catppuccin-mocha"
light = "catppuccin-latte"
# auto_switch = false
# name = "gruvbox-dark"       # always this one

[theme.colors]                # override single tokens, as #rrggbb
accent = "#ff8800"
```

Tokens: `bar`, `bar_text`, `popup` (pop-ups' background), `accent`, `accent_text`, `working`, `blocked_from`, `blocked_to`,
`done_from`, `done_to`, `error`, `added`, `removed`, `hunk`, `claude`, `codex`, `gemini`, `opencode`, `cursor`, `copilot`, `amp`, `wing`,
`wing_edge`, `wing_spot`, and for highlighted code `syntax_keyword`, `syntax_string`,
`syntax_comment`, `syntax_function`, `syntax_type`, `syntax_constant`, `syntax_property`.
With `NO_COLOR` set, Monarch draws with reverse video and bold instead.

## Agents driving Monarch

Agents in Monarch panes can watch and start other agents with the same commands you use. Every
pane has `MONARCH_PANE` (its own id, like `p3`) and `MONARCH_SESSION` set, and the commands default
to that session.

```sh
monarch agent explain                          # every pane's state, and why
monarch agent wait p3 --timeout 600            # until p3 needs a person (blocked, done, error)
monarch agent read p3                          # what it said when it stopped, in full
monarch new feat-parser --agent claude --detached
monarch pane send p4 "Add a parser. Run cargo test before you stop." --enter
monarch pane send p4 --enter < task.md         # a long prompt, as one paste
monarch tab rename parser --tab 2              # name the tab it opened
```

`monarch agent wait` exits 0 when the state is reached and 2 on timeout. `monarch agent read`
prints the agent's last message of its turn as its hooks delivered it (for an agent without hooks,
what its screen shows), and exits 2 when it has said nothing yet. `monarch pane send` types as if
you had; multi-line text arrives as one bracketed paste, so line breaks don't submit it early. It
refuses the pane it runs in.

`monarch setup` installs a skill that teaches Claude Code and Codex these commands
(`~/.claude/skills/monarch/`, `~/.agents/skills/monarch/`).

## Troubleshooting

`monarch doctor` checks the binary on `PATH`, the config, each agent's hooks and skill, git, the
terminal's colour support and running sessions, and prints a fix for anything wrong.
`monarch doctor --quiet` prints only what needs attention and a one-line verdict (`just install`
runs it after `monarch setup`).

- **An agent's state never changes.** Run `monarch setup`, then restart the agent: Gemini CLI
  and Copilot read hooks only when they start, and OpenCode's background service loads plugins
  when it starts (`opencode service restart`). Codex asks you to trust new hooks in its `/hooks`
  screen. `monarch agent explain p3` shows what Monarch
  last heard.
- **Clicks do nothing.** Check that your terminal's own mouse reporting is on (iTerm2 toggles it
  per tab with `Cmd-Opt-R`), and that `prefix m` hasn't turned Monarch's off.
- **Copying doesn't reach the clipboard.** Allow OSC 52 clipboard access in your terminal's
  settings.
- **`monarch setup` changed something you didn't want.** `monarch setup --uninstall` removes the
  hooks and skill; each edited file was backed up first.
