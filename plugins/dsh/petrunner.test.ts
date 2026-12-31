import { test } from "node:test"
import assert from "node:assert/strict"
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { execFileSync } from "node:child_process"
import * as plugin from "./petrunner.mjs"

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

function world(t: any, { want = { state: true, text: true } as any, mode = "", installed = true, at = "0.2.1", profile = "web" } = {}) {
  const home = mkdtempSync(join(tmpdir(), "petrunner-dsh-"))
  const bin = join(home, PROGRAM_DIR, at, inside(at))
  mkdirSync(bin, { recursive: true })
  if (installed) { if (WIN) copyFileSync(built, join(bin, PROGRAM)); else writeFileSync(join(bin, PROGRAM), STAND_IN, { mode: 0o755 }) }
  writeFileSync(join(bin, "want"), JSON.stringify({ t: "want", ...want }) + "\n")
  writeFileSync(join(bin, "mode"), mode)
  process.env.HOME = home
  process.env.LOCALAPPDATA = home
  process.env.SECRET_API_KEY = "SECRETKEY"
  delete process.env.XDG_DATA_HOME
  const file = (f: string) => { try { return readFileSync(join(bin, f), "utf8") } catch { return "" } }
  const lines = () => file("got").split("\n").slice(0, -1).map((l) => JSON.parse(l))
  const runs = () => file("runs").split("\n").slice(0, -1).map((l) => JSON.parse(l))
  const on: Record<string, any> = {}
  const undo: any[] = []
  const live: any[] = []
  const steered: any[] = []
  const agent = (id: string, header: any = {}) => ({ status: "idle", session: { id, header: { cwd: "/home/u/SECRETPARENT/my-project", ...header } }, steer: (m: any) => { steered.push(m) } })
  const load = () => plugin.apply({
    on: (name: string, f: any) => { on[name] = f },
    effect: (f: any) => { undo.push(f()) },
    get: (name: string) => name === "profileContext" ? { name: profile } : name === "agents" ? { list: () => live } : undefined,
  })
  const emit = (name: string, ...a: any[]) => assert.equal(on[name]?.(...a), undefined, name + " changes nothing in dsh")
  const create = (a: any) => { live.push(a); emit("agent/created", { agent: a, source: "startup" }) }
  const status = (a: any, s: string) => { a.status = s; emit("agent/status", { agent: a, status: s }) }
  const ev = (a: any, type: string, data: any = {}) => emit("session/event", a.session, { type, data, seq: 1, time: 1 })
  const say = async (line: object | string) => { writeFileSync(join(bin, "say.new"), typeof line === "string" ? line : JSON.stringify(line) + "\n"); renameSync(join(bin, "say.new"), join(bin, "say")); await until(() => !file("say")) }
  t.after(async () => {
    for (const f of undo) f()
    await sleep(100)
    for (const r of runs()) try { process.kill(r.pid) } catch {}
    try { rmSync(home, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 }) } catch {}
  })
  return { load, agent, create, status, ev, emit, say, lines, runs, file, undo, live, steered, on }
}

const gone = (pid: number) => { try { process.kill(pid, 0); return false } catch { return true } }
const opened = { t: "open", s: "s1", name: "my-project" }
const state = (e: string, s = "s1") => ({ t: "state", s, e })
const answer = (text: string) => ({ turn: 1, step: 1, message: { role: "assistant", content: [{ type: "reasoning", text: "SECRETTHOUGHT" }, { type: "text", text }, { type: "tool-call", name: "bash", arguments: "SECRETCMD" }] } })
const call = (name: string, callId = name) => ({ turn: 1, step: 1, callId, name, arguments: '{"command":"SECRETCMD"}' })
const result = (toolCallId: string) => ({ turn: 1, step: 1, message: { role: "tool", toolCallId, content: [{ type: "text", text: "SECRETOUTPUT" }] } })
const typed = (kind = "user", id = "m1") => ({ target: "next-turn", start: 0, inserted: [{ id, role: "user", source: { kind }, content: [{ type: "text", text: "SECRETPROMPT" }] }] })
const end = (kind: string) => ({ turn: 1, reason: { kind, error: { message: "SECRETERROR" } } })

const begin = async (w: any, a = w.agent("s1")) => { w.load(); w.create(a); await until(() => w.lines().length === 1); await sleep(100); return a }

test("a whole turn, and nothing secret reaches the child", async (t) => {
  const w = world(t), a = await begin(w)
  w.ev(a, "agent/inbox/spliced", typed())
  w.status(a, "running")
  w.ev(a, "turn/start", { turn: 1 })
  w.ev(a, "user/message", typed().inserted[0])
  w.ev(a, "step/start")
  w.ev(a, "assistant/message", answer("SECRETPREAMBLE"))
  w.ev(a, "tool/call", call("grep"))
  w.ev(a, "tool/result", result("grep"))
  w.ev(a, "tool/call", call("bash"))
  w.ev(a, "approval/asked", { id: "a1", toolName: "bash", reason: "SECRETCMD" })
  w.ev(a, "approval/decided", { id: "a1", outcome: "allowed-once" })
  w.ev(a, "tool/result", result("bash"))
  w.ev(a, "step/start")
  w.ev(a, "assistant/message", answer("All\u0007 good."))
  w.ev(a, "turn/end", end("completed"))
  w.status(a, "idle")
  await until(() => w.lines().some((l: any) => l.e === "done"))
  await sleep(100)
  assert.deepEqual(w.lines(), [opened, { t: "typed", s: "s1" }, state("think"), state("read"), state("think"), state("run"), state("wait"), state("run"), state("think"), { t: "text", s: "s1", text: "All good." }, state("done")])
  assert.doesNotMatch(w.file("got") + w.file("runs"), /SECRET/)
  assert.deepEqual(w.runs()[0].args, ["link", "dsh"])
})

test("a stop is idle, a failure is failed, and neither is read aloud", async (t) => {
  const w = world(t), a = await begin(w)
  for (const kind of ["aborted", "error"]) {
    w.status(a, "running")
    w.ev(a, "turn/start")
    w.ev(a, "assistant/message", answer("half"))
    w.ev(a, "turn/end", end(kind))
    w.status(a, "idle")
  }
  await until(() => w.lines().length === 5)
  assert.deepEqual(w.lines().slice(1), [state("think"), state("idle"), state("think"), state("failed")])
})

test("a question and a plan to approve wait for you", async (t) => {
  const w = world(t), a = await begin(w)
  w.status(a, "running")
  for (const name of ["ask_user_question", "exit_plan_mode"]) { w.ev(a, "tool/call", call(name)); w.ev(a, "tool/result", result(name)) }
  await until(() => w.lines().length === 6)
  assert.deepEqual(w.lines().slice(1), [state("think"), state("wait"), state("think"), state("wait"), state("think")])
})

test("a helper is no session of its own, and its approval waits at the one that started it", async (t) => {
  const w = world(t), a = await begin(w)
  const h = w.agent("h1", { origin: "subagent", parentSession: "s1" })
  w.create(h)
  w.status(a, "running")
  w.status(h, "running")
  w.ev(h, "agent/inbox/spliced", typed())
  w.ev(h, "tool/call", call("bash"))
  w.ev(h, "approval/asked", { id: "a1" })
  w.ev(h, "approval/decided", { id: "a1" })
  w.ev(h, "assistant/message", answer("SECRETHELPER"))
  w.ev(a, "assistant/message", answer("It works in the background."))
  w.ev(a, "turn/end", end("completed"))
  w.status(a, "idle")
  w.status(h, "idle")
  await until(() => w.lines().some((l: any) => l.e === "idle"))
  assert.deepEqual(w.lines(), [opened, state("think"), state("wait"), state("think"), state("run"), state("idle")])
})

test("a helper that goes while it asks leaves nothing waiting", async (t) => {
  const w = world(t), a = await begin(w)
  const h = w.agent("h1", { origin: "subagent", parentSession: "s1" })
  w.create(h)
  w.status(a, "running")
  w.status(h, "running")
  w.ev(h, "approval/asked", { id: "a1" })
  w.emit("agent/disposed", { agent: h })
  await until(() => w.lines().length === 4)
  assert.deepEqual(w.lines().slice(1), [state("think"), state("wait"), state("think")])
})

test("her words are steered in as yours, and refused while something waits", async (t) => {
  const w = world(t), a = await begin(w)
  await w.say({ t: "prompt", s: "s1", id: 1, text: "Go on." })
  await until(() => w.lines().some((l: any) => l.id === 1))
  assert.equal(w.steered.length, 1)
  const { id, ...m } = w.steered[0]
  assert.deepEqual(m, { role: "user", content: [{ type: "text", text: "Go on." }], source: { kind: "user" } })
  w.ev(a, "agent/inbox/spliced", typed("user", id))
  w.status(a, "running")
  await w.say({ t: "prompt", s: "s1", id: 2, text: "More." })
  await until(() => w.lines().some((l: any) => l.id === 2))
  w.ev(a, "approval/asked", { id: "a1" })
  await w.say({ t: "prompt", s: "s1", id: 3, text: "yes" })
  await until(() => w.lines().some((l: any) => l.id === 3))
  w.ev(a, "approval/decided", { id: "a1" })
  for (const [n, bad] of [{ s: "other", text: "x" }, { s: "s1", text: " " }, { s: "s1", text: "x".repeat(4001) }].entries()) await w.say({ t: "prompt", id: 4 + n, ...bad })
  await until(() => w.lines().some((l: any) => l.id === 6))
  assert.deepEqual(w.lines().filter((l: any) => l.t === "took").map((l: any) => l.how), ["sent", "steered", "no", "no", "no", "no"])
  assert.equal(w.steered.length, 2)
  assert.ok(!w.lines().some((l: any) => l.t === "typed"), "her own words are not typing")
})

test("only what you send is typing", async (t) => {
  const w = world(t), a = await begin(w)
  w.ev(a, "agent/inbox/spliced", typed("runtime-context"))
  w.ev(a, "agent/inbox/spliced", { target: "next-turn", start: 0, removedCount: 1, inserted: [] })
  w.ev(a, "agent/inbox/spliced", typed())
  await until(() => w.lines().length === 2)
  assert.deepEqual(w.lines()[1], { t: "typed", s: "s1" })
})

test("she is told only what she asks for, and catches up", async (t) => {
  const w = world(t, { want: { state: false, text: false } }), a = await begin(w)
  w.status(a, "running")
  await sleep(100)
  assert.deepEqual(w.lines(), [opened])
  await w.say({ t: "want", state: true, text: false })
  await until(() => w.lines().length === 2)
  w.ev(a, "assistant/message", answer("Not asked for."))
  w.ev(a, "turn/end", end("completed"))
  w.status(a, "idle")
  await until(() => w.lines().length === 3)
  assert.deepEqual(w.lines().slice(1), [state("think"), state("done")])
})

test("one link for all sessions, closed with the last, and again for a new one", async (t) => {
  const w = world(t), a = await begin(w), b = w.agent("s2")
  w.create(b)
  w.emit("agent/disposed", { agent: a })
  await until(() => w.lines().length === 3)
  assert.deepEqual(w.lines(), [opened, { ...opened, s: "s2" }, { t: "close", s: "s1" }])
  w.emit("agent/disposed", { agent: b })
  await until(() => gone(w.runs()[0].pid))
  w.create(w.agent("s3"))
  await until(() => w.runs().length === 2)
})

test("sessions that were there before it are found, and unloading ends the link", async (t) => {
  const w = world(t)
  w.live.push(w.agent("s1"))
  w.load()
  await until(() => w.lines().length === 1)
  w.undo.pop()()
  await until(() => gone(w.runs()[0].pid))
  assert.deepEqual(w.lines(), [opened, { t: "close", s: "s1" }])
})

test("one-shot and SDK profiles connect to nothing, an editor's does", async (t) => {
  for (const profile of ["headless", "sdk", "sdk-preset", "sdk-minimal", "cua-mcp"]) {
    const w = world(t, { profile })
    w.load()
    assert.deepEqual(Object.keys(w.on), [], profile)
  }
  await begin(world(t, { profile: "acp" }))
})

test("without her, or when she dies or hears nothing, dsh goes on", async (t) => {
  for (const o of [{ installed: false }, { mode: "die" }, { mode: "deaf" }]) {
    const w = world(t, o), a = w.agent("s1")
    w.load()
    w.create(a)
    await sleep(300)
    for (let i = 0; i < 200; i++) { w.status(a, "running"); w.ev(a, "assistant/message", answer("x".repeat(9000))); w.ev(a, "turn/end", end("completed")); w.status(a, "idle") }
    w.emit("session/event", { id: "nobody", header: {} }, { type: "tool/call", data: {} })
  }
})

test("a program built here is used before the downloaded one", async (t) => { await begin(world(t, { at: "local" })) })
