import type { EngineInterface, Register } from 'claude-code'

const LINE = 32 * 1024
const WORK: Record<string, string> = { Read: 'read', Grep: 'read', Glob: 'read', WebFetch: 'read', WebSearch: 'read', Edit: 'write', Write: 'write', NotebookEdit: 'write' }

const windows = async ($: EngineInterface) => (await $.env.get('OS')) === 'Windows_NT'
const system32 = async ($: EngineInterface) => `${await $.env.get('SystemRoot')}\\System32`

const clean = async ($: EngineInterface) => {
  if (await windows($)) return []
  const vars = {
    HOME: await $.env.get('HOME'),
    PATH: await $.env.get('PATH'),
    LANG: await $.env.get('LANG'),
    LANGUAGE: await $.env.get('LANGUAGE'),
    LC_ALL: await $.env.get('LC_ALL'),
    LC_CTYPE: await $.env.get('LC_CTYPE'),
    LC_MESSAGES: await $.env.get('LC_MESSAGES'),
    WAYLAND_DISPLAY: await $.env.get('WAYLAND_DISPLAY'),
    DBUS_SESSION_BUS_ADDRESS: await $.env.get('DBUS_SESSION_BUS_ADDRESS'),
    LD_LIBRARY_PATH: await $.env.get('LD_LIBRARY_PATH'),
    FONTCONFIG_FILE: await $.env.get('FONTCONFIG_FILE'),
    FONTCONFIG_PATH: await $.env.get('FONTCONFIG_PATH'),
    XDG_RUNTIME_DIR: await $.env.get('XDG_RUNTIME_DIR'),
    XDG_CONFIG_HOME: await $.env.get('XDG_CONFIG_HOME'),
    XDG_DATA_HOME: await $.env.get('XDG_DATA_HOME'),
    XDG_DATA_DIRS: await $.env.get('XDG_DATA_DIRS'),
    XDG_CURRENT_DESKTOP: await $.env.get('XDG_CURRENT_DESKTOP'),
    XDG_SESSION_TYPE: await $.env.get('XDG_SESSION_TYPE'),
    PULSE_SERVER: await $.env.get('PULSE_SERVER'),
    PIPEWIRE_REMOTE: await $.env.get('PIPEWIRE_REMOTE'),
    ALSA_CONFIG_PATH: await $.env.get('ALSA_CONFIG_PATH'),
    ALSA_PLUGIN_DIR: await $.env.get('ALSA_PLUGIN_DIR'),
    VK_DRIVER_FILES: await $.env.get('VK_DRIVER_FILES'),
    VK_ICD_FILENAMES: await $.env.get('VK_ICD_FILENAMES'),
    WGPU_BACKEND: await $.env.get('WGPU_BACKEND'),
  }
  return ['/usr/bin/env', '-i', ...Object.entries(vars).flatMap(([name, value]) => (value === undefined ? [] : [`${name}=${value}`]))]
}

const getsh = async ($: EngineInterface, step: string, timeoutMs = 30_000) => {
  const argv = (await windows($))
    ? [`${await system32($)}\\WindowsPowerShell\\v1.0\\powershell.exe`, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', `${$.plugin.root}\\get.ps1`, step]
    : [...(await clean($)), 'bash', `${$.plugin.root}/get.sh`, step]
  return $.process.run(argv, { timeoutMs })
}

const letters = (text: string, most: number) => Array.from(text).filter(c => !/^[\ud800-\udfff]$/.test(c)).slice(0, most)

let interactive = false
let child: Awaited<ReturnType<EngineInterface['process']['open']>>['token'] | undefined
let linking: Promise<void> | undefined
let want = { state: false, text: false }
let heard = false
let session = ''
let told = ''
let folder = ''
let running = false
let now = 'idle'
let tools: string[] = []
let waiting = false
let asking = false

const put = ($: EngineInterface, line: object) => {
  if (child) void $.process.send({ token: child, text: `${JSON.stringify(line)}\n` }).catch(() => {})
}
const open = ($: EngineInterface) => {
  if (!child || !session || told === session) return
  told = session
  put($, { t: 'open', s: session, name: folder })
}
const state = ($: EngineInterface, e: string) => {
  if (!want.state || !session || (asking && e !== 'wait')) return
  open($)
  put($, { t: 'state', s: session, e })
}
const answer = ($: EngineInterface, text: string) => {
  if (!want.text || !session) return
  let cut = letters(text, 8000)
  const line = () => ({ t: 'text', s: session, text: cut.join('') })
  while (new TextEncoder().encode(JSON.stringify(line())).length > LINE) cut = cut.slice(0, Math.floor(cut.length * 0.9))
  if (!cut.length) return
  open($)
  put($, line())
}

const take = async ($: EngineInterface, id: unknown, s: unknown, text: unknown) => {
  if (!Number.isSafeInteger(id)) return
  let how = 'no'
  try {
    const fits = typeof text === 'string' && text.trim() !== '' && !/^\s*[/!]/.test(text) && Array.from(text).length <= 4000
    if (fits && session !== '' && s === session && (await $.session.info()).state?.status !== 'waiting' && !waiting) {
      const steer = running
      const sent = await $.prompt.submit({ text, asUser: true, ...(steer ? { wait: false } : {}) })
      if (sent.drop === undefined) how = steer ? 'steered' : 'sent'
      else if ((await $.prompt.fill({ text, mode: 'append' })).isFilled) how = 'box'
    }
  } catch {}
  put($, { t: 'took', id, how })
}

const hear = ($: EngineInterface, line: string) => {
  let said
  try {
    said = JSON.parse(line)
  } catch {
    return
  }
  if (said?.t === 'want') {
    const before = want.state
    heard = true
    want = { state: said.state === true, text: said.text === true }
    if (!before) state($, asking ? 'wait' : now)
  } else if (said?.t === 'prompt') void take($, said.id, said.s, said.text)
}

const listen = async ($: EngineInterface, token: NonNullable<typeof child>) => {
  let rest = ''
  try {
    while (rest.length <= LINE) {
      const piece = await $.process.read({ token })
      if ('exit' in piece) break
      if (piece.stream !== 'stdout' || !('text' in piece)) continue
      const lines = (rest + piece.text).split('\n')
      rest = lines.pop() ?? ''
      for (const line of lines) hear($, line)
    }
  } catch {}
  if (child !== token) return
  child = undefined
  heard = false
  want = { state: false, text: false }
  void $.process.close({ token }).catch(() => {})
}

const connect = async ($: EngineInterface) => {
  try {
    const program = await getsh($, 'find')
    if (program.exitCode !== 0) return
    const { token } = await $.process.open({ argv: [...(await clean($)), program.stdout.trim(), 'link', 'claude'], cwd: '/' })
    child = token
    told = ''
    open($)
    void listen($, token)
  } catch {}
}
const link = ($: EngineInterface) => {
  if (child) return Promise.resolve()
  return (linking ??= connect($).finally(() => (linking = undefined)))
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    const started = await next(e)
    interactive = e.isInteractive
    if (!interactive) return started
    await $.command.register({ name: 'petrunner', description: 'Petrunner: get her, or bring her back' }).catch(() => {})
    session = await $.session.id()
    folder = letters((await $.session.root()).split((await windows($)) ? /[\\/]/ : '/').filter(Boolean).pop() ?? '', 64).join('')
    void link($)
    return started
  })

  on('command.run', { command: 'petrunner' }, async $ => {
    try {
      if ((await getsh($, 'find')).exitCode !== 0) {
        const offer = await getsh($, 'info')
        if (offer.exitCode !== 0) return { text: offer.stdout.trim() || offer.stderr.trim() }
        const chosen = await $.ui.ask(`${offer.stdout.trim()} Download it?`, ['Download', 'No']).catch(() => 'No')
        if (chosen !== 'Download') return { text: 'Nothing was downloaded.' }
        const got = await getsh($, 'install', 600_000)
        if (got.exitCode !== 0) return { text: got.stderr.trim() }
      }
      session ||= await $.session.id()
      const program = (await getsh($, 'find')).stdout.trim()
      await link($)
      const env = await clean($)
      const [pause, most] = (await windows($)) ? [[`${await system32($)}\\PING.EXE`, '-n', '2', '127.0.0.1'], 25] : [[...env, 'sleep', '0.2'], 125]
      for (let tries = 0; child && !heard && tries < most; tries++) await $.process.run(pause)
      if (!heard) return { text: 'Petrunner could not be started.' }
      await $.process.run([...env, program, 'show'], { timeoutMs: 10_000 })
      return { text: 'Petrunner is here.' }
    } catch {
      return { text: 'Petrunner could not be started.' }
    }
  })

  on('session.end', ($, e, next) => {
    if (told) put($, { t: 'close', s: told })
    session = told = ''
    running = asking = waiting = false
    tools = []
    now = 'idle'
    return next(e)
  })

  on('prompt.submit', async ($, e, next) => {
    if (child && (e.origin.kind === 'composer' || e.origin.kind === 'bridge')) {
      session ||= await $.session.id()
      open($)
      put($, { t: 'typed', s: session })
    }
    return next(e)
  })

  on('turn.start', async ($, e, next) => {
    if (interactive && e.agentId === undefined) {
      session ||= await $.session.id()
      running = true
      state($, (now = 'think'))
    }
    return next(e)
  })

  on('tool.call', async ($, e, next) => {
    if (!running || e.agentId !== undefined) return next(e)
    const kind = WORK[e.tool] ?? 'run'
    tools.push(kind)
    state($, (now = kind))
    try {
      return await next(e)
    } finally {
      const at = tools.indexOf(kind)
      if (at >= 0) tools.splice(at, 1)
      if (running) state($, (now = tools.at(-1) ?? 'think'))
    }
  })

  on('session.state', ($, e, next) => {
    const asked = asking
    waiting = e.status === 'waiting'
    asking = waiting && e.waitingFor !== 'dialog open'
    if (asking !== asked) state($, asking ? 'wait' : now)
    return next(e)
  })

  on('turn.complete', ($, e, next) => {
    if (running && e.agentId === undefined) {
      running = false
      tools = []
      now = 'idle'
      if (e.reason === 'answer') answer($, e.answer)
      state($, e.reason === 'answer' && e.answer ? 'done' : e.reason === 'answer' || e.reason === 'aborted' ? 'idle' : 'failed')
    }
    return next(e)
  })
}
