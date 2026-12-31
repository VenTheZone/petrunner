import { spawn } from "node:child_process"
import { randomUUID } from "node:crypto"
import { accessSync, constants, statSync } from "node:fs"
import { homedir } from "node:os"
import { basename, isAbsolute, join } from "node:path"

const VERSION = "0.2.1"
const WIN = process.platform === "win32"
const MAC = process.platform === "darwin"
const ENV = WIN
  ? /^(SYSTEMROOT|SYSTEMDRIVE|WINDIR|USERPROFILE|APPDATA|LOCALAPPDATA|PROGRAMDATA|TEMP|TMP|PATH|LANG|LANGUAGE|(LC|VK|WGPU)_.*)$/i
  : /^(HOME|PATH|LANG|LANGUAGE|WAYLAND_DISPLAY|DBUS_SESSION_BUS_ADDRESS|LD_LIBRARY_PATH|FONTCONFIG_FILE|FONTCONFIG_PATH|(LC|XDG|VK|WGPU|PULSE|PIPEWIRE|ALSA)_.*)$/
const KINDS = { read: "read", read_image: "read", grep: "read", glob: "read", lsp: "read", skill: "read", web_search: "read", web_fetch: "read", edit: "write", write: "write", apply_patch: "write", str_replace_editor: "write" }
const ASKS = ["ask_user_question", "exit_plan_mode"]
const BUSY = ["think", "read", "write", "run", "wait"]
const SILENT = ["headless", "sdk", "sdk-preset", "sdk-minimal", "cua-mcp"]
const IDLE = 10 * 60_000

const folder = () => {
  if (WIN) {
    const local = process.env.LOCALAPPDATA
    return local && isAbsolute(local) ? join(local, "petrunner") : undefined
  }
  const data = process.env.XDG_DATA_HOME
  return join(data?.startsWith("/") ? data : join(process.env.HOME || homedir(), ".local/share"), "petrunner")
}
const installed = () => {
  const base = folder()
  return base ? ["local", VERSION].map((at) => join(base, at, MAC && at === VERSION ? "Petrunner.app/Contents/MacOS" : "", WIN ? "petrunner.exe" : "petrunner")).find((program) => {
    try { accessSync(program, constants.X_OK); return statSync(program).isFile() } catch { return false }
  }) : undefined
}

export const name = "petrunner"

export function apply(ctx) {
  if (SILENT.includes(ctx.get("profileContext")?.name)) return
  const sessions = new Map()
  const sent = new Set()
  let child
  let want = { state: false, text: false }
  let unread = 0
  let heard = false
  let rested = false
  let over = false
  let timer

  const send = (line) => {
    if (!child) return
    if (unread > 1 << 20) return void child.kill("SIGKILL")
    const out = JSON.stringify(line) + "\n"
    unread += out.length
    child.stdin.write(out, () => { unread -= out.length })
  }

  const start = () => {
    const program = !child && !over && installed()
    if (!program) return
    let next
    try {
      next = spawn(program, ["link", "dsh"], { cwd: "/", windowsHide: true, stdio: ["pipe", "pipe", "ignore"], env: Object.fromEntries(Object.entries(process.env).filter(([k]) => ENV.test(k))) })
    } catch { return }
    child = next
    rested = false
    unread = 0
    heard = false
    const gone = () => { if (child === next) { child = undefined; want = { state: false, text: false } } }
    next.on("error", gone)
    next.on("exit", gone)
    next.stdin.on("error", () => {})
    let buffer = ""
    next.stdout.setEncoding("utf8")
    next.stdout.on("data", (data) => {
      const lines = (buffer + data).split("\n")
      buffer = lines.pop()
      if (buffer.length > 32768) return void next.kill("SIGKILL")
      for (const line of lines) if (child === next) hear(line)
    })
    next.unref()
    next.stdin.unref?.()
    next.stdout.unref?.()
    for (const x of sessions.values()) if (!x.parent) send({ t: "open", s: x.id, name: x.name })
  }

  const stop = () => {
    const old = child
    if (!old) return
    for (const x of sessions.values()) if (!x.parent) send({ t: "close", s: x.id })
    child = undefined
    want = { state: false, text: false }
    old.stdin.end()
    setTimeout(() => old.kill("SIGKILL"), 2000).unref()
  }

  const rest = () => {
    if (!child || [...sessions.values()].some((x) => x.agent.status === "running" || x.asks.size)) return
    stop()
    rested = true
  }
  const stir = () => {
    clearTimeout(timer)
    timer = setTimeout(rest, IDLE)
    timer.unref()
    if (rested) start()
  }

  const hear = (line) => {
    let said
    try { said = JSON.parse(line) } catch { return }
    if (said?.t === "prompt") return prompt(said)
    if (said?.t !== "want") return
    const before = want.state
    want = { state: said.state === true, text: said.text === true }
    for (const x of sessions.values()) {
      if (want.state && !before && !x.parent && (BUSY.includes(x.state) || x.missed)) send({ t: "state", s: x.id, e: x.state })
      x.missed = false
    }
    heard = true
  }

  const prompt = ({ s, id, text }) => {
    if (!Number.isInteger(id)) return
    const x = sessions.get(s)
    let how = "no"
    if (x && !x.parent && !x.asks.size && typeof text === "string" && text.trim() && [...text].length <= 4000) {
      const message = { id: randomUUID(), role: "user", content: [{ type: "text", text }], source: { kind: "user" } }
      const busy = x.agent.status === "running"
      sent.add(message.id)
      try { x.agent.steer(message); how = busy ? "steered" : "sent" } catch { sent.delete(message.id) }
    }
    send({ t: "took", id, how })
  }

  const set = (x, state) => {
    if (state !== "wait") x.work = state !== "done" && state !== "failed" ? state : "idle"
    const now = x.asks.size ? "wait" : state
    if (x.state === now) return
    x.state = now
    if (want.state) send({ t: "state", s: x.id, e: now })
    else if (!heard) x.missed = true
  }

  const root = (x) => {
    for (let up = 0; x?.parent && up < 8; up++) x = sessions.get(x.parent)
    return x
  }
  const ended = (x) => {
    const top = root(x)
    if (!top) return
    top.helpers.delete(x.id)
    for (const [ask, by] of top.asks) if (by === x.id) top.asks.delete(ask)
    set(top, top.agent.status === "running" || top.helpers.size ? top.work : "idle")
  }

  const create = (agent) => {
    const { id, header } = agent.session
    if (sessions.has(id)) return
    const x = { id, agent, parent: header.origin === "subagent" ? header.parentSession ?? "?" : undefined, name: basename(header.cwd ?? ""), state: "idle", work: "idle", asks: new Map(), tools: new Map(), helpers: new Set(), text: "" }
    sessions.set(id, x)
    if (x.parent) return
    stir()
    if (child) send({ t: "open", s: id, name: x.name })
    else start()
  }

  const status = (x, now) => {
    const top = root(x)
    if (!top) return
    if (x.parent) {
      if (now === "running") top.helpers.add(x.id)
      else ended(x)
    } else if (now === "running") set(x, "think")
    else if (BUSY.includes(x.state) && !x.helpers.size) {
      x.asks.clear()
      set(x, "idle")
    }
  }

  const event = (x, { type, data }) => {
    const top = root(x)
    if (!top) return
    if (type === "approval/asked" || (type === "tool/call" && ASKS.includes(data.name))) {
      top.asks.set(data.id ?? data.callId, x.id)
      return set(top, "wait")
    }
    if (top.asks.delete(type === "approval/decided" ? data.id : type === "tool/result" ? data.message.toolCallId : undefined)) return set(top, top.work)
    if (x.parent) return
    if (type === "agent/inbox/spliced") {
      for (const m of data.inserted) if (!sent.delete(m.id) && m.source.kind === "user") send({ t: "typed", s: x.id })
    } else if (type === "turn/start" || type === "step/start") {
      x.tools.clear()
      x.text = ""
      set(x, "think")
    } else if (type === "tool/call") {
      const kind = KINDS[data.name] ?? "run"
      x.tools.set(data.callId, kind)
      set(x, kind)
    } else if (type === "tool/result") {
      if (x.tools.delete(data.message.toolCallId)) set(x, [...x.tools.values()].at(-1) ?? "think")
    } else if (type === "assistant/message") {
      x.text = data.message.content.map((c) => (c.type === "text" ? c.text : "")).join("")
    } else if (type === "turn/end") {
      const how = data.reason.kind
      for (const [ask, by] of x.asks) if (by === x.id) x.asks.delete(ask)
      const end = how === "error" ? "failed" : how !== "completed" && how !== "max-tokens" ? "idle" : x.helpers.size ? "run" : "done"
      const text = [...x.text.toWellFormed().replace(/[\x00-\x08\x0b-\x1f\x7f]/g, "")].slice(0, 8000).join("")
      if (end === "done" && want.text && text.trim()) send({ t: "text", s: x.id, text })
      x.text = ""
      set(x, end)
    }
  }

  const safe = (f) => (...a) => { try { f(...a) } catch {} }
  const known = (id, f) => {
    const x = sessions.get(id)
    if (!x) return
    stir()
    f(x)
  }
  ctx.on("agent/created", safe(({ agent }) => create(agent)))
  ctx.on("agent/status", safe(({ agent, status: now }) => known(agent.session.id, (x) => status(x, now))))
  ctx.on("session/event", safe((session, e) => known(session.id, (x) => event(x, e))))
  ctx.on("agent/disposed", safe(({ agent }) => {
    const x = sessions.get(agent.session.id)
    if (x?.agent !== agent) return
    sessions.delete(x.id)
    if (x.parent) return ended({ ...x })
    send({ t: "close", s: x.id })
    if (![...sessions.values()].some((other) => !other.parent)) stop()
  }))
  ctx.effect(() => () => {
    over = true
    clearTimeout(timer)
    stop()
  })
  for (const agent of ctx.get("agents")?.list() ?? []) safe(create)(agent)
}
