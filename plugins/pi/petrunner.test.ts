import { test } from "node:test"
import assert from "node:assert/strict"
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { execFileSync } from "node:child_process"
import extension from "./index.ts"

const WIN = process.platform === "win32"
const PROGRAM = WIN ? "petrunner.exe" : "petrunner"
const PROGRAM_DIR = WIN ? "petrunner" : ".local/share/petrunner"
const inside = (at: string) => process.platform === "darwin" && at === "0.2.1" ? "Petrunner.app/Contents/MacOS" : ""
const STAND_IN = `#!/usr/bin/env node
const fs = require("node:fs"), at = (f) => require("node:path").join(process.platform === "win32" ? require("node:path").dirname(process.execPath) : __dirname, f)
const read = (f) => { try { return fs.readFileSync(at(f), "utf8") } catch { return "" } }
const mode = read("mode")
fs.appendFileSync(at("runs"), JSON.stringify({ pid: process.pid, args: process.argv.slice(2), env: process.env, cwd: process.cwd(), err: process.platform === "win32" ? "" : process.platform === "linux" ? fs.readlinkSync("/proc/self/fd/2") : fs.fstatSync(2).rdev === fs.statSync("/dev/null").rdev ? "/dev/null" : "not /dev/null" }) + "\\n")
setTimeout(() => process.stdout.write(read("want")), mode === "slow" ? 500 : 0)
if (mode === "die") setTimeout(() => process.exit(1), 50)
setTimeout(() => process.exit(0), 30000)
if (mode !== "deaf") {
  process.stdin.on("data", (d) => fs.appendFileSync(at("got"), d))
  process.stdin.on("end", () => process.exit(0))
  setInterval(() => { const line = read("say"); if (line) { fs.rmSync(at("say")); process.stdout.write(line) } }, 10)
}
`

const built = (() => {
  if (!WIN) return ""
  const dir = mkdtempSync(join(tmpdir(), "petrunner-stand-in-"))
  writeFileSync(join(dir, "stand-in.js"), STAND_IN.slice(STAND_IN.indexOf("\n") + 1))
  execFileSync(process.execPath, ["build", "--compile", join(dir, "stand-in.js"), "--outfile", join(dir, PROGRAM)])
  process.on("exit", () => { try { rmSync(dir, { recursive: true, force: true }) } catch {} })
  return join(dir, PROGRAM)
})()

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
const until = async (f: () => any) => { for (let i = 0; i < 1500; i++) { if (f()) return; await sleep(10) } assert.fail("timed out: " + f) }

function world(t: any, { want = { state: true, text: true } as any, mode = "", installed = true, at = "0.2.1" } = {}) {
  const home = mkdtempSync(join(tmpdir(), "petrunner-pi-"))
  const bin = join(home, PROGRAM_DIR, at, inside(at))
  mkdirSync(bin, { recursive: true })
  if (installed) { if (WIN) copyFileSync(built, join(bin, PROGRAM)); else writeFileSync(join(bin, PROGRAM), STAND_IN, { mode: 0o755 }) }
  writeFileSync(join(bin, "want"), JSON.stringify({ t: "want", ...want }) + "\n")
  writeFileSync(join(bin, "mode"), mode)
  process.env.HOME = home
  process.env.LOCALAPPDATA = home
  process.env.SECRET_API_KEY = "SECRETKEY"
  delete process.env.XDG_DATA_HOME
  delete process.env.PETRUNNER_PI
  const file = (f: string) => { try { return readFileSync(join(bin, f), "utf8") } catch { return "" } }
  const lines = () => file("got").split("\n").slice(0, -1).map((l) => JSON.parse(l))
  const runs = () => file("runs").split("\n").slice(0, -1).map((l) => JSON.parse(l))
  const calls: any[] = []
  const loaded: any[] = []
  const load = (kind = "tui", id = "s1") => {
    const on: Record<string, any> = {}
    let idle = true
    const ctx = { mode: kind, cwd: "/home/u/SECRETPARENT/my-project", isIdle: () => idle, sessionManager: { getSessionId: () => id } }
    extension({ on: (name: string, f: any) => { on[name] = f }, sendUserMessage: (...a: any[]) => { calls.push(a) } } as any)
    const emit = (type: string, event: any = {}) => {
      if (type === "agent_start") idle = false
      if (type === "agent_settled") idle = true
      assert.equal(on[type]({ type, ...event }, ctx), undefined, type + " changes nothing in Pi")
    }
    emit("session_start", { reason: "startup" })
    const it = { emit }
    loaded.push(it)
    return it
  }
  const say = async (line: object | string) => { writeFileSync(join(bin, "say.new"), typeof line === "string" ? line : JSON.stringify(line) + "\n"); renameSync(join(bin, "say.new"), join(bin, "say")); await until(() => !file("say")) }
  const set = (f: string, value: string) => writeFileSync(join(bin, f), value)
  t.after(async () => {
    for (const p of loaded) p.emit("session_shutdown", { reason: "quit" })
    await sleep(100)
    for (const r of runs()) try { process.kill(r.pid) } catch {}
    try { rmSync(home, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 }) } catch {}
  })
  return { load, say, set, file, lines, runs, calls }
}

const gone = (pid: number) => { try { process.kill(pid, 0); return false } catch { return true } }

const answer = (text: string, stopReason = "stop") => ({ message: { role: "assistant", stopReason, errorMessage: "SECRETERROR", content: [{ type: "thinking", thinking: "SECRETTHOUGHT" }, { type: "text", text }, { type: "toolCall", name: "bash", arguments: { command: "SECRETCMD" } }] } })
const tool = (toolName: string, toolCallId = toolName) => ({ toolCallId, toolName, args: { command: "SECRETCMD", path: "SECRETFILE" } })
const ran = (toolCallId: string) => ({ toolCallId, result: "SECRETOUTPUT", isError: false })
const ui = { kind: "confirm", title: "Allow SECRETCMD?" }
const typed = { t: "typed", s: "s1" }
const opened = { t: "open", s: "s1", name: "my-project" }
const state = (e: string) => ({ t: "state", s: "s1", e })

const begin = async (w: any, p: any = w.load()) => { await until(() => w.lines().length === 1); await sleep(100); return p }

const turn: [string, any?][] = [
  ["input", { text: "SECRETPROMPT", source: "interactive" }],
  ["message_end", { message: { role: "user", content: [{ type: "text", text: "SECRETPROMPT" }] } }],
  ["agent_start"],
  ["turn_start"],
  ["message_end", answer("SECRETPREAMBLE", "toolUse")],
  ["tool_execution_start", tool("bash")],
  ["ui_prompt_start", ui],
  ["ui_prompt_end", ui],
  ["tool_execution_end", ran("bash")],
  ["message_end", { message: { role: "toolResult", toolName: "subagent", content: [{ type: "text", text: "SECRETHELPERANSWER SECRETOUTPUT" }] } }],
  ["turn_start"],
  ["message_end", answer("All good.")],
  ["agent_settled", { aborted: false }],
]

test("nothing secret reaches the child", async (t) => {
  const w = world(t)
  const p = await begin(w)
  for (const [type, event] of turn) p.emit(type, event)
  await until(() => w.lines().some((l) => l.e === "done"))
  await sleep(100)
  assert.deepEqual(w.lines(), [opened, typed, state("think"), state("run"), state("wait"), state("run"), state("think"), { t: "text", s: "s1", text: "All good." }, state("done")])
  assert.doesNotMatch(w.file("got") + w.file("runs"), /SECRET/)
  assert.deepEqual(w.runs()[0].args, ["link", "pi"])
})

test("a helper's Pi connects to nothing", async (t) => {
  const w = world(t)
  w.load("print")
  w.load("json")
  process.env.PETRUNNER_PI = "1"
  const p = w.load("rpc")
  for (const [type, event] of turn) p.emit(type, event)
  await sleep(300)
  assert.equal(w.runs().length, 0)
  delete process.env.PETRUNNER_PI
  w.load("rpc")
  await until(() => w.runs().length === 1)
})

test("want decides what is sent, in the order of the turn", async (t) => {
  const quiet = world(t, { want: { state: false, text: false } })
  const a = await begin(quiet)
  for (const [type, event] of turn) a.emit(type, event)
  a.emit("session_shutdown", { reason: "new" })
  await until(() => quiet.lines().length === 3)
  assert.deepEqual(quiet.lines(), [opened, typed, { t: "close", s: "s1" }])

  const w = world(t, { want: { state: false, text: false } })
  const b = await begin(w)
  b.emit("agent_start")
  b.emit("tool_execution_start", tool("edit"))
  await sleep(100)
  await w.say({ t: "want", state: true, text: false })
  await until(() => w.lines().length === 2)
  for (const [type, event] of [
    ["ui_prompt_start", ui], ["ui_prompt_end", ui], ["message_end", answer("Not asked for.")], ["agent_settled", { aborted: false }],
    ["agent_start"], ["tool_execution_start", tool("grep")], ["message_end", answer("", "error")], ["agent_settled", { aborted: false }],
    ["agent_start"], ["message_end", answer("half", "aborted")], ["agent_settled", { aborted: true }],
    ["ui_prompt_start", ui], ["ui_prompt_end", ui],
    ["session_shutdown", { reason: "quit" }],
  ] as [string, any?][]) b.emit(type, event)
  await until(() => w.lines().at(-1).t === "close")
  assert.deepEqual(w.lines(), [opened, state("write"), state("wait"), state("write"), state("done"), state("think"), state("read"), state("failed"), state("think"), state("idle"), { t: "close", s: "s1" }])
})

test("a child that is missing, dies or does not read holds nothing up", async (t) => {
  for (const mode of ["missing", "die", "deaf"]) {
    const w = world(t, { mode, installed: mode !== "missing" })
    const p = w.load()
    if (mode !== "missing") await until(() => w.runs().length === 1)
    await sleep(200)
    p.emit("agent_start")
    const start = Date.now()
    for (let i = 0; i < 80000; i++) p.emit("tool_execution_start", tool(i % 2 ? "read" : "bash", "t" + i))
    assert.ok(Date.now() - start < 10000, mode + " took " + (Date.now() - start) + " ms")
    await sleep(200)
    assert.equal(w.runs().length, mode === "missing" ? 0 : 1, mode + ": no retries")
    if (mode === "deaf") await until(() => gone(w.runs()[0].pid))
    if (mode === "die") {
      await until(() => gone(w.runs()[0].pid))
      await sleep(100)
      w.load("tui", "s2")
      await until(() => w.runs().length === 2)
    }
  }
})

test("no prompt while an approval or a question is open", async (t) => {
  const w = world(t)
  const p = await begin(w)
  let id = 0
  const spoken = async (s: string = "s1", text: any = "/do it") => {
    await w.say({ t: "prompt", s, id: ++id, text })
    await until(() => w.lines().some((l) => l.id === id))
    return w.lines().find((l) => l.id === id).how
  }

  p.emit("agent_start")
  p.emit("ui_prompt_start", ui)
  assert.equal(await spoken(), "no")
  p.emit("ui_prompt_end", ui)
  assert.equal(await spoken("s9"), "no")
  assert.equal(await spoken("s1", 5), "no")
  assert.equal(await spoken("s1", "  "), "no")
  assert.equal(await spoken("s1", "x".repeat(4001)), "no")
  assert.equal(w.calls.length, 0)

  assert.equal(await spoken(), "steered")
  p.emit("agent_settled", { aborted: false })
  p.emit("ui_prompt_start", ui)
  assert.equal(await spoken(), "no")
  p.emit("ui_prompt_end", ui)
  assert.equal(await spoken(), "sent")
  assert.deepEqual(w.calls[1], ["/do it", { deliverAs: "steer" }])
  p.emit("input", { text: "/do it", source: "extension" })
  await sleep(100)
  assert.equal(w.lines().filter((l) => l.t === "typed").length, 0)
})

test("a turn that ends before she is up is still told", async (t) => {
  const w = world(t, { mode: "slow" })
  const p = w.load()
  p.emit("agent_start")
  p.emit("message_end", answer("", "error"))
  p.emit("agent_settled", { aborted: false })
  await until(() => w.lines().length === 2)
  assert.deepEqual(w.lines(), [opened, state("failed")])
})

test("a long answer is cut to 8,000 characters", async (t) => {
  const w = world(t)
  const p = await begin(w)
  p.emit("agent_start")
  p.emit("message_end", answer("\u0001\ud800" + "\u{1F433}".repeat(9000)))
  p.emit("agent_settled", { aborted: false })
  await until(() => w.lines().some((l) => l.e === "done"))
  const line = w.file("got").split("\n").find((l) => l.includes('"text"'))!
  assert.equal([...JSON.parse(line).text].length, 8000)
  assert.ok(Buffer.byteLength(line) <= 32 * 1024, "one line she accepts")
})

const got = async (w: any, ...all: any[]) => {
  await until(() => w.lines().length >= all.length + 1)
  await sleep(100)
  assert.deepEqual(w.lines(), [opened, ...all])
}
const play = (p: any, all: [string, any?][]) => { for (const [type, event] of all) p.emit(type, event) }

test("tools side by side show the one that is still open", async (t) => {
  const w = world(t)
  const p = await begin(w)
  play(p, [["agent_start"], ["tool_execution_start", tool("bash", "a")], ["tool_execution_start", tool("read", "b")], ["tool_execution_end", ran("b")], ["tool_execution_end", ran("a")]])
  await got(w, state("think"), state("run"), state("read"), state("run"), state("think"))
})

test("an open dialog stays shown", async (t) => {
  const w = world(t)
  const p = await begin(w)
  play(p, [["agent_start"], ["ui_prompt_start", ui], ["tool_execution_start", tool("read")], ["turn_start"], ["ui_prompt_end", ui]])
  await got(w, state("think"), state("wait"), state("think"))
})

test("only the answer of a turn that went well is sent, and only once", async (t) => {
  const w = world(t)
  const p = await begin(w)
  play(p, [
    ["agent_start"], ["message_end", answer("SECRETFAILED", "error")], ["agent_settled", { aborted: false }],
    ["agent_start"], ["message_end", answer("One.")], ["agent_settled", { aborted: false }],
    ["agent_start"], ["agent_settled", { aborted: false }],
  ])
  await got(w, state("think"), state("failed"), state("think"), { t: "text", s: "s1", text: "One." }, state("done"), state("think"), state("done"))
  assert.equal(process.env.PETRUNNER_PI, String(process.pid))
})

test("no prompt while Pi compacts by hand", async (t) => {
  const w = world(t)
  const p = await begin(w)
  let id = 0
  const spoken = async () => {
    await w.say({ t: "prompt", s: "s1", id: ++id, text: "do it" })
    await until(() => w.lines().some((l) => l.id === id))
    return w.lines().find((l) => l.id === id).how
  }
  for (const end of ["session_compact", "session_compact_failed"]) {
    p.emit("session_before_compact", { reason: "manual" })
    assert.equal(await spoken(), "no")
    p.emit(end, { reason: "manual" })
    assert.equal(await spoken(), "sent")
  }
  p.emit("session_before_compact", { reason: "threshold" })
  assert.equal(await spoken(), "sent")
})

test("the child is kept at arm's length", async (t) => {
  const broken = world(t, { installed: false })
  broken.set(PROGRAM, "#!/nonexistent\n")
  chmodSync(join(process.env.HOME!, PROGRAM_DIR, "0.2.1", inside("0.2.1"), PROGRAM), 0o755)
  broken.load().emit("agent_start")
  await sleep(300)

  const w = world(t)
  await begin(w)
  assert.deepEqual([w.runs()[0].cwd, w.runs()[0].err], WIN ? [join(process.cwd(), "/").slice(0, 3), ""] : ["/", "/dev/null"])
  await w.say("x".repeat(40000))
  await until(() => gone(w.runs()[0].pid))

  const deaf = world(t, { mode: "deaf" })
  const c = deaf.load()
  await until(() => deaf.runs().length === 1)
  c.emit("session_shutdown", { reason: "quit" })
  await until(() => gone(deaf.runs()[0].pid))
})

test("a program built here is used before the downloaded one", async (t) => {
  const w = world(t, { at: "local" })
  const download = join(process.env.HOME!, PROGRAM_DIR, "0.2.1")
  mkdirSync(download, { recursive: true })
  writeFileSync(join(download, PROGRAM), "#!/bin/sh\n", { mode: 0o755 })
  process.env.XDG_DATA_HOME = "relative"
  w.load()
  await until(() => w.lines().length === 1)
})
