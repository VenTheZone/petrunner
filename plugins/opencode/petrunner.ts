import { spawn } from "node:child_process"
import { accessSync, constants, statSync } from "node:fs"
import { homedir } from "node:os"
import { basename, isAbsolute, join } from "node:path"

const VERSION = "0.2.0"
(globalThis as any).n = 0
const WIN = process.platform === "win32"
const MAC = process.platform === "darwin"
const ENV = WIN
  ? /^(SYSTEMROOT|SYSTEMDRIVE|WINDIR|USERPROFILE|APPDATA|LOCALAPPDATA|PROGRAMDATA|TEMP|TMP|PATH|LANG|LANGUAGE|(LC|VK|WGPU)_.*)$/i
  : /^(HOME|PATH|LANG|LANGUAGE|WAYLAND_DISPLAY|DBUS_SESSION_BUS_ADDRESS|LD_LIBRARY_PATH|FONTCONFIG_FILE|FONTCONFIG_PATH|(LC|XDG|VK|WGPU|PULSE|PIPEWIRE|ALSA)_.*)$/
const KINDS: any = { read: "read", glob: "read", grep: "read", webfetch: "read", websearch: "read", skill: "read", edit: "write", write: "write", patch: "write" }
const BUSY = ["think", "read", "write", "run", "wait"]
const IDLE = 10 * 60_000
const TYPES = [
  "session.created", "session.moved", "session.deleted", "session.archived", "session.inbox.enqueued",
  "session.execution.started", "session.execution.succeeded", "session.execution.failed", "session.execution.interrupted",
  "session.step.started", "session.tool.input.started", "session.tool.success", "session.tool.failed", "session.text.ended", "session.compaction.started",
  "permission.asked", "permission.replied", "form.created", "form.replied", "form.cancelled",
]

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

export default {
  id: "petrunner",
  setup(ctx: any) {
    const sessions = new Map<string, any>()
    const abort = new AbortController()
    let child: any
    let want = { state: false, text: false }
    let unread = 0
    let heard = false
    let rested = false
    let timer: any

    const send = (line: object) => {
      if (!child) return
      if (unread > 1 << 20) return void child.kill("SIGKILL")
      const out = JSON.stringify(line) + "\n"
      unread += out.length
      child.stdin.write(out, () => { unread -= out.length })
      if ((globalThis as any).diag !== child && (unread > 500000 || child.stdin.writableLength > 500000)) { (globalThis as any).diag = child; console.log("DIAG queue", unread, child.stdin.writableLength) }
      if (line && (line as any).t === "state" && ++(globalThis as any).n % 10000 === 0) console.log("DIAG at", unread, child.stdin.writableLength)
    }
    const mine = (x: any) => x.here && !x.parent

    const start = () => {
      const program = !child && !abort.signal.aborted && installed()
      if (!program) return
      let next: any
      try {
        next = spawn(program, ["link", "opencode"], { cwd: "/", windowsHide: true, stdio: ["pipe", "pipe", "ignore"], env: Object.fromEntries(Object.entries(process.env).filter(([k]) => ENV.test(k))) })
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
      next.stdout.on("data", (data: string) => {
        const lines = (buffer + data).split("\n")
        buffer = lines.pop()!
        if (buffer.length > 32768) return void next.kill("SIGKILL")
        for (const line of lines) if (child === next) hear(line)
      })
      next.unref()
      next.stdin.unref?.()
      next.stdout.unref?.()
      for (const x of sessions.values()) if (mine(x)) send({ t: "open", s: x.id, name: x.name })
    }

    const stop = () => {
      const old = child
      if (!old) return
      for (const x of sessions.values()) if (mine(x)) send({ t: "close", s: x.id })
      child = undefined
      want = { state: false, text: false }
      old.stdin.end()
      setTimeout(() => old.kill("SIGKILL"), 2000).unref()
    }

    const rest = () => {
      if (!child || [...sessions.values()].some((x) => x.busy || x.asks.size || x.helpers.size)) return
      stop()
      rested = true
    }

    const hear = (line: string) => {
      let said: any
      try { said = JSON.parse(line) } catch { return }
      if (said?.t === "prompt") return void prompt(said)
      if (said?.t !== "want") return
      const before = want.state
      want = { state: said.state === true, text: said.text === true }
      for (const x of sessions.values()) {
        if (want.state && !before && mine(x) && (BUSY.includes(x.state) || x.missed)) send({ t: "state", s: x.id, e: x.state })
        x.missed = false
      }
      heard = true
    }

    const prompt = async ({ s, id, text }: any) => {
      if (!Number.isInteger(id)) return
      const took = (how: string) => send({ t: "took", id, how })
      const x = sessions.get(s)
      if (!x || !mine(x) || typeof text !== "string" || !text.trim() || [...text].length > 4000) return took("no")
      try {
        if ((await ctx.permission.list({ sessionID: s })).length || (await ctx.session.form.list({ sessionID: s })).length || x.asks.size) return took("no")
        const how = x.busy ? "steered" : "sent"
        await ctx.session.prompt({ sessionID: s, text, delivery: "steer", metadata: { petrunner: true } })
        took(how)
      } catch { took("no") }
    }

    const set = (x: any, state: string) => {
      if (state !== "wait") x.work = state !== "done" && state !== "failed" ? state : x.helpers.size ? "run" : "idle"
      const now = x.asks.size ? "wait" : state
      if (x.state === now) return
      x.state = now
      if (want.state) send({ t: "state", s: x.id, e: now })
      else if (!heard) x.missed = true
    }

    const session = async (id: string) => {
      let x = sessions.get(id)
      if (x) return x
      const info = await ctx.session.get({ sessionID: id })
      const here = info.location.directory === ctx.location.directory && info.location.workspaceID === ctx.location.workspaceID
      x = { id, here, parent: info.parentID, name: basename(info.location.directory), state: "idle", work: "idle", busy: false, compact: false, asks: new Map(), tools: new Map(), helpers: new Set(), text: "" }
      sessions.set(id, x)
      if (mine(x)) {
        if (child) send({ t: "open", s: id, name: x.name })
        else start()
      }
      return x
    }

    const root = async (x: any) => {
      for (let up = 0; x.parent && up < 8; up++) x = await session(x.parent)
      return x
    }

    const settle = (top: any, id: string) => { for (const [ask, by] of top.asks) if (by === id) top.asks.delete(ask) }
    const over = (top: any, id: string) => {
      top.helpers.delete(id)
      settle(top, id)
      set(top, top.busy || top.helpers.size ? top.work : "idle")
    }

    const on = async ({ type, data }: any) => {
      const id = data.sessionID ?? data.form?.sessionID
      if (!id?.startsWith("ses")) return
      if (type === "session.deleted" || type === "session.archived" || type === "session.moved") {
        const x = sessions.get(id)
        if (x && mine(x)) send({ t: "close", s: id })
        sessions.delete(id)
        for (const top of sessions.values()) if (top.helpers.has(id) || [...top.asks.values()].includes(id)) over(top, id)
        return
      }
      const x = await session(id)
      const top = await root(x)
      if (!top.here) return
      clearTimeout(timer)
      timer = setTimeout(rest, IDLE)
      timer.unref()
      if (rested) start()
      if (type === "permission.asked" || type === "form.created") {
        top.asks.set(data.id ?? data.form.id, id)
        return set(top, "wait")
      }
      if (type === "permission.replied" || type === "form.replied" || type === "form.cancelled") {
        top.asks.delete(data.requestID ?? data.id)
        return set(top, top.work)
      }
      if (x.parent) {
        if (type === "session.execution.started") top.helpers.add(id)
        else if (type.startsWith("session.execution.")) over(top, id)
        return
      }
      if (type === "session.inbox.enqueued") {
        if (data.item.type === "user" && !data.item.payload.metadata?.petrunner) send({ t: "typed", s: id })
      } else if (type === "session.execution.started") {
        x.busy = true
        x.compact = false
        x.tools.clear()
        x.text = ""
        set(x, "think")
      } else if (type === "session.step.started") {
        x.text = ""
        set(x, "think")
      } else if (type === "session.tool.input.started") {
        const kind = KINDS[data.name] ?? "run"
        x.tools.set(data.id, kind)
        set(x, kind)
      } else if (type === "session.tool.success" || type === "session.tool.failed") {
        if (x.tools.delete(data.id)) set(x, [...x.tools.values()].at(-1) ?? "think")
      } else if (type === "session.compaction.started") x.compact = data.reason === "manual"
      else if (type === "session.text.ended") x.text += (x.text && "\n") + data.text
      else if (type.startsWith("session.execution.")) {
        x.busy = false
        x.tools.clear()
        settle(x, id)
        if (type === "session.execution.succeeded") {
          const end = x.compact ? "idle" : x.helpers.size ? "run" : "done"
          const text = [...x.text.toWellFormed().replace(/[\x00-\x08\x0b-\x1f\x7f]/g, "")].slice(0, 8000).join("")
          if (end === "done" && want.text && text.trim()) send({ t: "text", s: id, text })
          set(x, end)
        } else set(x, type === "session.execution.failed" ? "failed" : "idle")
        x.text = ""
      }
    }

    void (async () => {
      for await (const event of ctx.event.subscribe({ signal: abort.signal, types: TYPES })) {
        try { await on(event) } catch {}
      }
    })().catch(() => {})

    return () => {
      abort.abort()
      clearTimeout(timer)
      stop()
    }
  },
}
