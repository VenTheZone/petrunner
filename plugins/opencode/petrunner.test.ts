import { test } from "node:test"
import assert from "node:assert/strict"
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { execFileSync } from "node:child_process"
import plugin from "./petrunner.ts"

const WIN = process.platform === "win32"
const PROGRAM = WIN ? "petrunner.exe" : "petrunner"
const PROGRAM_DIR = WIN ? "petrunner" : ".local/share/petrunner"
const inside = (at: string) => process.platform === "darwin" && at === "0.2.0" ? "Petrunner.app/Contents/MacOS" : ""
const STAND_IN = `#!/usr/bin/env node
const fs = require("node:fs"), at = (f) => require("node:path").join(process.platform === "win32" ? require("node:path").dirname(process.execPath) : __dirname, f)
const read = (f) => { try { return fs.readFileSync(at(f), "utf8") } catch { return "" } }
const mode = read("mode")
fs.appendFileSync(at("runs"), JSON.stringify({ pid: process.pid, args: process.argv.slice(2), env: process.env, cwd: process.cwd(), err: process.platform === "win32" ? "" : process.platform === "linux" ? fs.readlinkSync("/proc/self/fd/2") : fs.fstatSync(2).rdev === fs.statSync("/dev/null").rdev ? "/dev/null" : "not /dev/null" }) + "\\n")
if (mode !== "slow") process.stdout.write(read("want"))
if (mode === "die") process.exit(1)
if (mode === "slow") { setTimeout(() => process.stdout.write(read("want")), 500) }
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

const gone = (pid: number) => { try { process.kill(pid, 0); return false } catch { return true } }

const info: any = {
  ses_a: { location: { directory: "/home/u/SECRETPARENT/my-project" }, title: "SECRETTITLE" },
  ses_b: { location: { directory: "/home/u/other" } },
  ses_h: { location: { directory: "/home/u/SECRETPARENT/my-project" }, parentID: "ses_a" },
  ses_c: { location: { directory: "/home/u/SECRETPARENT/my-project" } },
  ses_w: { location: { directory: "/home/u/other" }, parentID: "ses_a" },
}

function world(t: any, { want = { state: true, text: true } as any, mode = "", installed = true, at = "0.2.0" } = {}) {
  const home = mkdtempSync(join(tmpdir(), "petrunner-oc-"))
  const bin = join(home, PROGRAM_DIR, at, inside(at))
  mkdirSync(bin, { recursive: true })
  if (installed) { if (WIN) copyFileSync(built, join(bin, PROGRAM)); else writeFileSync(join(bin, PROGRAM), STAND_IN, { mode: 0o755 }) }
  writeFileSync(join(bin, "want"), JSON.stringify({ t: "want", ...want }) + "\n")
  writeFileSync(join(bin, "mode"), mode)
  process.env.HOME = home
  process.env.LOCALAPPDATA = home
  delete process.env.XDG_DATA_HOME
  process.env.SECRET_API_KEY = "SECRETKEY"
  const file = (f: string) => { try { return readFileSync(join(bin, f), "utf8") } catch { return "" } }
  const lines = () => file("got").split("\n").slice(0, -1).map((l) => JSON.parse(l))
  const runs = () => file("runs").split("\n").slice(0, -1).map((l) => JSON.parse(l))
  const calls: any[] = []
  const open = { permissions: [] as any[], forms: [] as any[], refuse: false }
  const copies: { push: (e: any) => void; pending: () => number; stop: () => void }[] = []
  const load = (directory = "/home/u/SECRETPARENT/my-project") => {
    const queue: any[] = []
    let wake = () => {}
    const stop = plugin.setup({
      location: { directory },
      event: { async *subscribe({ signal }: any) {
        signal.addEventListener("abort", () => wake())
        while (!signal.aborted) {
          while (queue.length) yield queue.shift()
          await new Promise<void>((r) => (wake = r))
        }
      } },
      session: {
        get: async ({ sessionID }: any) => info[sessionID],
        prompt: async (p: any) => { if (open.refuse) throw new Error("no"); calls.push(p) },
        form: { list: async () => open.forms },
      },
      permission: { list: async () => open.permissions },
    }) as () => void
    const copy = { push: (e: any) => { queue.push(e); wake() }, pending: () => queue.length, stop }
    copies.push(copy)
    return copy
  }
  const say = async (line: object | string) => { writeFileSync(join(bin, "say.new"), typeof line === "string" ? line : JSON.stringify(line) + "\n"); renameSync(join(bin, "say.new"), join(bin, "say")); await until(() => !file("say")) }
  const set = (f: string, value: string) => writeFileSync(join(bin, f), value)
  t.after(async () => {
    for (const c of copies) c.stop()
    await sleep(100)
    for (const r of runs()) try { process.kill(r.pid) } catch {}
    try { rmSync(home, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 }) } catch {}
  })
  return { load, say, set, file, lines, runs, calls, open }
}

const ev = (type: string, sessionID: string, data: any = {}) => ({ type, data: { sessionID, ...data } })
const typed = (s: string, type = "user", metadata?: any) => ev("session.inbox.enqueued", s, { item: { type, payload: { text: "SECRETPROMPT", metadata }, delivery: "steer" } })
const tool = (s: string, name: string, id = name) => ev("session.tool.input.started", s, { id, name, input: { command: "SECRETCMD", path: "SECRETFILE" } })
const ran = (s: string, id: string, end = "success") => ev("session.tool." + end, s, { id, content: [{ type: "text", text: "SECRETOUTPUT" }] })
const started = (s: string) => ev("session.execution.started", s)
const succeeded = (s: string) => ev("session.execution.succeeded", s)
const said = (s: string, text: string) => ev("session.text.ended", s, { text })
const asked = (s: string, id = "per_1") => ev("permission.asked", s, { id, action: "shell", resources: ["SECRETCMD SECRETFILE"] })
const replied = (s: string, id = "per_1") => ev("permission.replied", s, { requestID: id, reply: "once" })
const state = (e: string, s = "ses_a") => ({ t: "state", s, e })
const opened = { t: "open", s: "ses_a", name: "my-project" }

const begin = async (w: any, copy: any) => {
  copy.push(ev("session.created", "ses_a"))
  await until(() => w.lines().length === 1)
  await sleep(100)
}

const turn = [
  typed("ses_a"),
  ev("session.execution.started", "ses_a"),
  ev("session.step.started", "ses_a"),
  ev("session.text.ended", "ses_a", { text: "SECRETTHOUGHT" }),
  tool("ses_a", "shell"),
  asked("ses_a"),
  replied("ses_a"),
  ran("ses_a", "shell"),
  tool("ses_a", "subagent"),
  ev("session.created", "ses_h", { parentID: "ses_a" }),
  typed("ses_h"),
  ev("session.execution.started", "ses_h"),
  tool("ses_h", "read"),
  ev("session.text.ended", "ses_h", { text: "SECRETHELPERANSWER" }),
  ev("session.execution.succeeded", "ses_h"),
  ev("session.step.started", "ses_a"),
  ev("session.text.ended", "ses_a", { text: "All good." }),
  ev("session.execution.succeeded", "ses_a"),
  typed("ses_a", "synthetic"),
]

test("nothing secret reaches the child", async (t) => {
  const w = world(t)
  const copy = w.load()
  await begin(w, copy)
  for (const e of turn) copy.push(e)
  await until(() => w.lines().some((l) => l.e === "done"))
  await sleep(100)
  assert.deepEqual(w.lines(), [opened, { t: "typed", s: "ses_a" }, state("think"), state("run"), state("wait"), state("run"), state("think"), state("run"), state("think"), { t: "text", s: "ses_a", text: "All good." }, state("done")])
  assert.doesNotMatch(w.file("got") + w.file("runs"), /SECRET/)
  assert.deepEqual(w.runs()[0].args, ["link", "opencode"])
})

test("want decides what is sent, in the order of the turn", async (t) => {
  const quiet = world(t, { want: { state: false, text: false } })
  const a = quiet.load()
  await begin(quiet, a)
  for (const e of turn) a.push(e)
  await sleep(300)
  a.stop()
  await until(() => quiet.lines().length === 3)
  assert.deepEqual(quiet.lines(), [opened, { t: "typed", s: "ses_a" }, { t: "close", s: "ses_a" }])

  const w = world(t, { want: { state: false, text: false } })
  const b = w.load()
  await begin(w, b)
  b.push(ev("session.execution.started", "ses_a"))
  b.push(tool("ses_a", "edit"))
  await sleep(100)
  await w.say({ t: "want", state: true, text: false })
  await until(() => w.lines().length === 2)
  for (const e of [
    ev("form.created", "", { sessionID: undefined, form: { id: "frm_1", sessionID: "ses_a", title: "SECRETQUESTION" } }),
    ev("form.replied", "ses_a", { id: "frm_1" }),
    ev("session.text.ended", "ses_a", { text: "Not asked for." }),
    ev("session.execution.succeeded", "ses_a"),
    ev("session.execution.started", "ses_a"),
    tool("ses_a", "grep"),
    ev("session.execution.failed", "ses_a", { error: { message: "SECRETERROR" } }),
    ev("session.execution.started", "ses_a"),
    ev("session.execution.interrupted", "ses_a", { reason: "user" }),
    ev("session.deleted", "ses_a"),
  ]) b.push(e)
  await until(() => w.lines().at(-1).t === "close")
  assert.deepEqual(w.lines(), [opened, state("write"), state("wait"), state("write"), state("done"), state("think"), state("read"), state("failed"), state("think"), state("idle"), { t: "close", s: "ses_a" }])
})

test("a child that is missing, dies or does not read holds nothing up", async (t) => {
  const busy = (copy: any, n: number) => { for (let i = 0; i < n; i++) copy.push(tool("ses_a", i % 2 ? "read" : "shell", "t" + i)) }

  for (const mode of ["missing", "die", "deaf"]) {
    const w = world(t, { mode, installed: mode !== "missing" })
    const copy = w.load()
    copy.push(ev("session.created", "ses_a"))
    if (mode !== "missing") await until(() => w.runs().length === 1)
    await sleep(200)
    const start = Date.now()
    busy(copy, 40000)
    await until(() => !copy.pending())
    assert.ok(Date.now() - start < 10000, mode + " took " + (Date.now() - start) + " ms")
    await sleep(200)
    assert.equal(w.runs().length, mode === "missing" ? 0 : 1, mode + ": no retries")
    if (mode === "deaf") await until(() => gone(w.runs()[0].pid))
    if (mode === "die") {
      await until(() => gone(w.runs()[0].pid))
      await sleep(100)
      copy.push(ev("session.created", "ses_c"))
      await until(() => w.runs().length === 2)
    }
  }
})

test("no prompt while an approval or a question is open", async (t) => {
  const w = world(t)
  const copy = w.load()
  await begin(w, copy)
  let id = 0
  const spoken = async (s: string = "ses_a", text: any = "do it") => {
    await w.say({ t: "prompt", s, id: ++id, text })
    await until(() => w.lines().some((l) => l.id === id))
    return w.lines().find((l) => l.id === id).how
  }
  const push = async (e: any) => { copy.push(e); await sleep(50) }

  await push(ev("session.execution.started", "ses_a"))
  await push(asked("ses_a"))
  assert.equal(await spoken(), "no")
  await push(replied("ses_a"))
  await push(ev("form.created", "", { sessionID: undefined, form: { id: "frm_1", sessionID: "ses_a" } }))
  assert.equal(await spoken(), "no")
  await push(ev("form.cancelled", "ses_a", { id: "frm_1" }))
  await push(ev("session.execution.started", "ses_h"))
  await push(asked("ses_h", "per_2"))
  assert.equal(await spoken(), "no")
  assert.equal(await spoken("ses_h"), "no")
  await push(replied("ses_h", "per_2"))
  await push(succeeded("ses_h"))
  w.open.permissions = [{}]
  assert.equal(await spoken(), "no")
  w.open.permissions = []
  w.open.forms = [{}]
  assert.equal(await spoken(), "no")
  w.open.forms = []
  assert.equal(await spoken("ses_nobody"), "no")
  assert.equal(await spoken("ses_a", 5), "no")
  assert.equal(await spoken("ses_a", "x".repeat(4001)), "no")
  assert.equal(w.calls.length, 0)

  assert.equal(await spoken(), "steered")
  await push(ev("session.execution.succeeded", "ses_a"))
  assert.equal(await spoken(), "sent")
  assert.deepEqual(w.calls[1], { sessionID: "ses_a", text: "do it", delivery: "steer", metadata: { petrunner: true } })
  await push(typed("ses_a", "user", { petrunner: true }))
  assert.equal(w.lines().filter((l) => l.t === "typed").length, 0)
})

test("a turn that ends before she is up is still told", async (t) => {
  const w = world(t, { mode: "slow" })
  const copy = w.load()
  for (const e of [ev("session.execution.started", "ses_a"), ev("session.execution.failed", "ses_a")]) copy.push(e)
  await until(() => w.lines().length === 2)
  assert.deepEqual(w.lines(), [opened, state("failed")])
})

test("a long answer is cut to 8,000 characters", async (t) => {
  const w = world(t)
  const copy = w.load()
  await begin(w, copy)
  for (const e of [ev("session.execution.started", "ses_a"), ev("session.text.ended", "ses_a", { text: "\u0001\ud800" + "\u{1F433}".repeat(9000) }), ev("session.execution.succeeded", "ses_a")]) copy.push(e)
  await until(() => w.lines().some((l) => l.e === "done"))
  const line = w.file("got").split("\n").find((l) => l.includes('"text"'))!
  assert.equal([...JSON.parse(line).text].length, 8000)
  assert.ok(Buffer.byteLength(line) <= 32 * 1024, "one line she accepts")
})

const play = async (w: any, copy: any, events: any[]) => {
  await begin(w, copy)
  for (const e of events) copy.push(e)
}
const got = async (w: any, ...all: any[]) => {
  await until(() => w.lines().length >= all.length + 1)
  await sleep(100)
  assert.deepEqual(w.lines(), [opened, ...all])
}
const helper = [ev("session.created", "ses_h", { parentID: "ses_a" }), started("ses_h")]

test("a background helper: one cheer at the real end, and none for an answer to its approval", async (t) => {
  const w = world(t)
  await play(w, w.load(), [
    started("ses_a"), tool("ses_a", "subagent"), ...helper, ran("ses_a", "subagent"), said("ses_a", "SECRETWAITING"), succeeded("ses_a"),
    asked("ses_h"), replied("ses_h"), succeeded("ses_h"),
    started("ses_a"), said("ses_a", "All good."), succeeded("ses_a"),
  ])
  await got(w, state("think"), state("run"), state("think"), state("run"), state("wait"), state("run"), state("idle"), state("think"), { t: "text", s: "ses_a", text: "All good." }, state("done"))
})

test("after a failed turn an answer to a helper's approval does not fail again", async (t) => {
  const w = world(t)
  await play(w, w.load(), [started("ses_a"), ...helper, ev("session.execution.failed", "ses_a"), asked("ses_h"), replied("ses_h"), succeeded("ses_h")])
  await got(w, state("think"), state("failed"), state("wait"), state("run"), state("idle"))
})

test("a deleted helper is not waited for", async (t) => {
  const w = world(t)
  await play(w, w.load(), [started("ses_a"), ...helper, succeeded("ses_a"), asked("ses_h"), ev("session.deleted", "ses_h")])
  await got(w, state("think"), state("run"), state("wait"), state("idle"))
})

test("tools side by side show the one that is still open", async (t) => {
  const w = world(t)
  await play(w, w.load(), [
    started("ses_a"), tool("ses_a", "shell", "a"), tool("ses_a", "read", "b"), ran("ses_a", "b"), ran("ses_a", "a", "failed"),
    tool("ses_a", "edit", "c"), ev("session.execution.interrupted", "ses_a"), ran("ses_a", "c", "failed"),
  ])
  await got(w, state("think"), state("run"), state("read"), state("run"), state("think"), state("write"), state("idle"))
})

test("an open approval stays shown, and Esc on it ends it", async (t) => {
  const w = world(t)
  await play(w, w.load(), [started("ses_a"), asked("ses_a"), tool("ses_a", "read"), ev("session.step.started", "ses_a"), ev("session.execution.interrupted", "ses_a"), started("ses_a"), succeeded("ses_a")])
  await got(w, state("think"), state("wait"), state("idle"), state("think"), state("done"))
})

test("the cheer is not for a compaction", async (t) => {
  const w = world(t)
  await play(w, w.load(), [started("ses_a"), ev("session.compaction.started", "ses_a", { reason: "manual" }), succeeded("ses_a"), started("ses_a"), ev("session.compaction.started", "ses_a", { reason: "auto" }), succeeded("ses_a")])
  await got(w, state("think"), state("idle"), state("think"), state("done"))
})

test("an event that cannot be handled does not end the plugin, and a helper elsewhere is heard once", async (t) => {
  const w = world(t)
  const copies = [w.load(), w.load("/home/u/other")]
  const push = (e: any) => { for (const c of copies) c.push(e) }
  push(ev("session.created", "ses_a"))
  await until(() => w.lines().length === 1)
  await sleep(100)
  for (const e of [started("ses_gone"), started("ses_a"), ev("session.created", "ses_w", { parentID: "ses_a" }), asked("ses_w")]) push(e)
  await got(w, state("think"), state("wait"))
})

test("a prompt the harness does not take is answered with no", async (t) => {
  const w = world(t)
  await begin(w, w.load())
  w.open.refuse = true
  await w.say({ t: "prompt", s: "ses_a", id: 1, text: "do it" })
  await until(() => w.lines().length === 2)
  assert.deepEqual(w.lines()[1], { t: "took", id: 1, how: "no" })
})

test("after ten idle minutes the link closes, and the next prompt opens a new one", async (t) => {
  const real = globalThis.setTimeout
  globalThis.setTimeout = ((f: any, ms?: number) => real(f, ms === 600_000 ? 1000 : ms)) as any
  t.after(() => { globalThis.setTimeout = real })
  const w = world(t)
  const copy = w.load()
  await play(w, copy, [started("ses_a"), tool("ses_a", "shell")])
  await sleep(1500)
  assert.equal(gone(w.runs()[0].pid), false, "a tool that runs long is not cut off")
  copy.push(ran("ses_a", "shell"))
  copy.push(succeeded("ses_a"))
  await until(() => gone(w.runs()[0].pid))
  assert.equal(w.lines().at(-1).t, "close")
  const before = w.lines().length
  copy.push(typed("ses_a"))
  copy.push(started("ses_a"))
  copy.push(tool("ses_a", "shell"))
  await until(() => w.lines().length >= before + 3)
  assert.equal(w.runs().length, 2)
  assert.deepEqual(w.lines().slice(before), [opened, { t: "typed", s: "ses_a" }, state("run")])
  for (const e of [ran("ses_a", "shell"), said("ses_a", "After the rest."), succeeded("ses_a")]) copy.push(e)
  await until(() => w.lines().at(-1).e === "done")
  assert.deepEqual(w.lines().at(-2), { t: "text", s: "ses_a", text: "After the rest." }, "the new link asks anew and gets the answer")
})

test("a new link is told of every session, and knows nothing of what the old one wanted", async (t) => {
  const w = world(t)
  const copy = w.load()
  await play(w, copy, [started("ses_a")])
  await until(() => w.lines().length === 2)
  process.kill(w.runs()[0].pid)
  await until(() => gone(w.runs()[0].pid))
  await sleep(100)
  w.set("mode", "mute")
  w.set("want", "")
  copy.push(ev("session.created", "ses_c"))
  await until(() => w.lines().length === 4)
  copy.push(tool("ses_a", "read"))
  await sleep(200)
  assert.deepEqual(w.lines().slice(2), [opened, { ...opened, s: "ses_c" }])
})

test("the child is kept at arm's length", async (t) => {
  const broken = world(t, { installed: false })
  broken.set(PROGRAM, "#!/nonexistent\n")
  chmodSync(join(process.env.HOME!, PROGRAM_DIR, "0.2.0", inside("0.2.0"), PROGRAM), 0o755)
  const a = broken.load()
  a.push(ev("session.created", "ses_a"))
  await sleep(300)
  assert.equal(a.pending(), 0)

  const w = world(t)
  await begin(w, w.load())
  assert.deepEqual([w.runs()[0].cwd, w.runs()[0].err], WIN ? [join(process.cwd(), "/").slice(0, 3), ""] : ["/", "/dev/null"])
  await w.say("x".repeat(40000))
  await sleep(3000)
  console.log("DIAG", w.runs().length, w.runs()[0].pid, gone(w.runs()[0].pid), execFileSync("ps", ["-ax", "-o", "pid,ppid,stat,command"]).toString().split("\n").filter((l) => l.includes("petrunner")).join(" | "))
  await until(() => gone(w.runs()[0].pid))

  const deaf = world(t, { mode: "deaf" })
  const c = deaf.load()
  c.push(ev("session.created", "ses_a"))
  await until(() => deaf.runs().length === 1)
  c.stop()
  await until(() => gone(deaf.runs()[0].pid))
})

test("a program built here is used before the downloaded one", async (t) => {
  const w = world(t, { at: "local" })
  const download = join(process.env.HOME!, PROGRAM_DIR, "0.2.0")
  mkdirSync(download, { recursive: true })
  writeFileSync(join(download, PROGRAM), "#!/bin/sh\n", { mode: 0o755 })
  process.env.XDG_DATA_HOME = "relative"
  w.load().push(ev("session.created", "ses_a"))
  await until(() => w.lines().length === 1)
})

test("loaded once per folder, each session is reported once", async (t) => {
  const w = world(t)
  const copies = [w.load(), w.load("/home/u/other")]
  const push = (e: any) => { for (const c of copies) c.push(e) }
  push(ev("session.created", "ses_a"))
  push(ev("session.created", "ses_b"))
  await until(() => w.lines().length === 2)
  await sleep(100)
  for (const s of ["ses_a", "ses_b"]) {
    push(typed(s))
    push(ev("session.execution.started", s))
    push(ev("session.execution.succeeded", s))
  }
  await until(() => w.lines().length === 8)
  await sleep(100)
  for (const [s, name] of [["ses_a", "my-project"], ["ses_b", "other"]]) {
    assert.deepEqual(w.lines().filter((l) => l.s === s), [{ t: "open", s, name }, { t: "typed", s }, state("think", s), state("done", s)])
  }
})
