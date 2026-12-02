// Monarch's OpenCode plugin: tells Monarch what each OpenCode session is
// doing (working, waiting on a permission, done) by passing OpenCode's
// events to `monarch hook opencode`, which turns them into Monarch's
// states. `monarch setup` writes this file and `monarch setup --uninstall`
// removes it; edits are overwritten on the next setup.

import { spawn } from "node:child_process"

const MONARCH = "__MONARCH_PROGRAM__"
const EVENTS = __MONARCH_EVENTS__

// A private server (`opencode --standalone`, run as `serve --stdio`) is a
// child of the pane's opencode and carries the pane's environment. The
// shared background service may have inherited some other pane's, so its
// reports go out without one and Monarch places them by directory.
const inPane = process.argv.includes("--stdio")
const env = { ...process.env }
if (!inPane) {
  for (const name of ["MONARCH_PANE", "MONARCH_SOCKET", "MONARCH_SESSION"]) delete env[name]
}

export default {
  id: "monarch",
  setup(ctx) {
    const controller = new AbortController()
    const watch = async () => {
      const state = { tools: new Map(), dirs: new Map(), replies: new Map(), children: new Set() }
      for await (const event of ctx.event.subscribe({ signal: controller.signal, types: EVENTS })) {
        const payload = describe(event, state, ctx)
        if (payload) await report(payload)
      }
    }
    watch().catch(() => {})
    return () => controller.abort()
  },
}

// The event with what Monarch needs that OpenCode sent separately: the
// session's directory, the tool's name and the turn's last reply. `null`
// for events kept only for that, and for sub-agents' sessions.
function describe(event, state, ctx) {
  const data = event.data ?? {}
  const session = data.sessionID
  if (event.type === "session.created") {
    if (data.parentID) state.children.add(session)
    state.dirs.set(session, data.location?.directory)
  }
  if (state.children.has(session)) return null
  if (event.type === "session.tool.input.started") {
    state.tools.set(data.id, data.name)
    return null
  }
  if (event.type === "session.text.ended") {
    state.replies.set(session, data.text)
    return null
  }
  const cwd = event.location?.directory ?? state.dirs.get(session) ?? ctx.location?.directory
  const reply = event.type === "session.execution.succeeded" ? state.replies.get(session) : undefined
  return { type: event.type, data, cwd, tool: state.tools.get(data.id), reply }
}

// Runs the hook and waits for it, so reports arrive in order.
function report(payload) {
  return new Promise((done) => {
    try {
      const child = spawn(MONARCH, ["hook", "opencode"], { env, stdio: ["pipe", "ignore", "ignore"] })
      child.on("error", done)
      child.on("close", done)
      child.stdin.on("error", () => {})
      child.stdin.end(JSON.stringify(payload))
    } catch {
      done()
    }
  })
}
