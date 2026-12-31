import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent"
import { spawn } from "node:child_process"
import { accessSync, constants, statSync } from "node:fs"
import { homedir } from "node:os"
import { basename, isAbsolute, join } from "node:path"

const VERSION = "0.2.1"
const WIN = process.platform === "win32"
const MAC = process.platform === "darwin"
const ENV = WIN
  ? /^(SYSTEMROOT|SYSTEMDRIVE|WINDIR|USERPROFILE|APPDATA|LOCALAPPDATA|PROGRAMDATA|TEMP|TMP|PATH|LANG|LANGUAGE|(LC|VK|WGPU)_.*)$/i
  : /^(HOME|PATH|LANG|LANGUAGE|WAYLAND_DISPLAY|DBUS_SESSION_BUS_ADDRESS|LD_LIBRARY_PATH|FONTCONFIG_FILE|FONTCONFIG_PATH|(LC|XDG|VK|WGPU|PULSE|PIPEWIRE|ALSA)_.*)$/
const KINDS: Record<string, string> = { read: "read", grep: "read", find: "read", ls: "read", edit: "write", write: "write" }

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

export default function (pi: ExtensionAPI) {
  let ctx: ExtensionContext | undefined
  let session = ""
  let child: any
  let want = { state: false, text: false }
  let unread = 0
  let heard = false
  let missed = false
  let asking = false
  let now = "idle"
  let work = "idle"
  let last: { stopReason?: string; text: string } | undefined
  let compacting = false
  const tools = new Map<string, string>()

  const send = (line: object) => {
    if (!child) return
    if (unread > 1 << 20) return void child.kill("SIGKILL")
    const out = JSON.stringify(line) + "\n"
    unread += out.length
    child.stdin.write(out, () => { unread -= out.length })
  }

  const set = (state: string) => {
    if (!ctx) return
    if (state !== "wait") work = state
    const next = asking && !ctx.isIdle() ? "wait" : state
    if (next === now) return
    now = next
    if (want.state) send({ t: "state", s: session, e: next })
    else if (!heard) missed = true
  }

  const prompt = ({ s, id, text }: any) => {
    if (!Number.isInteger(id)) return
    let how = "no"
    if (ctx && s === session && !asking && !compacting && typeof text === "string" && text.trim() && [...text].length <= 4000) {
      try {
        const busy = !ctx.isIdle()
        pi.sendUserMessage(text, { deliverAs: "steer" })
        how = busy ? "steered" : "sent"
      } catch {}
    }
    send({ t: "took", id, how })
  }

  const hear = (line: string) => {
    let said: any
    try { said = JSON.parse(line) } catch { return }
    if (said?.t === "prompt") return prompt(said)
    if (said?.t !== "want") return
    const before = want.state
    want = { state: said.state === true, text: said.text === true }
    if (want.state && !before && (missed || !["idle", "done", "failed"].includes(now))) send({ t: "state", s: session, e: now })
    missed = false
    heard = true
  }

  const start = (name: string) => {
    const program = installed()
    if (!program) return
    let next: any
    try {
      next = spawn(program, ["link", "pi"], { cwd: "/", windowsHide: true, stdio: ["pipe", "pipe", "ignore"], env: Object.fromEntries(Object.entries(process.env).filter(([k]) => ENV.test(k))) })
    } catch { return }
    child = next
    const gone = () => { if (child === next) child = undefined }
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
    send({ t: "open", s: session, name })
  }

  pi.on("session_start", (_, c) => {
    if (c.mode !== "tui" && c.mode !== "rpc") return
    if (c.mode === "rpc" && process.env.PETRUNNER_PI && process.env.PETRUNNER_PI !== String(process.pid)) return
    process.env.PETRUNNER_PI = String(process.pid)
    ctx = c
    session = c.sessionManager.getSessionId()
    start(basename(c.cwd))
  })
  pi.on("session_shutdown", () => {
    const old = child
    if (old) {
      send({ t: "close", s: session })
      child = undefined
      old.stdin.end()
      setTimeout(() => old.kill("SIGKILL"), 2000).unref()
    }
    ctx = undefined
  })

  pi.on("input", (e) => { if (ctx && e.source !== "extension") send({ t: "typed", s: session }) })
  pi.on("session_before_compact", (e) => { compacting = e.reason === "manual" })
  pi.on("session_compact", () => { compacting = false })
  pi.on("session_compact_failed", () => { compacting = false })
  pi.on("agent_start", () => { last = undefined; tools.clear(); set("think") })
  pi.on("turn_start", () => { set("think") })
  pi.on("tool_execution_start", (e) => {
    const kind = KINDS[e.toolName] ?? "run"
    tools.set(e.toolCallId, kind)
    set(kind)
  })
  pi.on("tool_execution_end", (e) => { if (tools.delete(e.toolCallId)) set([...tools.values()].at(-1) ?? "think") })
  pi.on("ui_prompt_start", () => { asking = true; if (ctx && !ctx.isIdle()) set("wait") })
  pi.on("ui_prompt_end", () => { asking = false; set(work) })
  pi.on("message_end", ({ message }) => {
    if (message.role === "assistant") last = { stopReason: message.stopReason, text: message.content.map((c) => (c.type === "text" ? c.text : "")).join("") }
  })
  pi.on("agent_settled", (e) => {
    const end = e.aborted ? "idle" : last?.stopReason === "error" ? "failed" : "done"
    if (ctx && end === "done" && want.text && last) {
      const text = [...last.text.toWellFormed().replace(/[\x00-\x08\x0b-\x1f\x7f]/g, "")].slice(0, 8000).join("")
      if (text.trim()) send({ t: "text", s: session, text })
    }
    set(end)
  })
}
