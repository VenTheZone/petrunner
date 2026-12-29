import { expect, mock, test } from 'claude-code/testing'
import type { TestBody } from 'claude-code/testing'

type Setup = { program?: boolean; reads?: boolean; published?: boolean; choose?: string; info?: string; drop?: boolean; answers?: 'want' | 'exit'; taken?: boolean; slow?: Promise<void>; windows?: boolean }

const stage = async ($: Parameters<TestBody>[0], on: Parameters<TestBody>[1], setup: Setup = {}, interactive = true) => {
  const seen = { sent: [] as any[], opened: [] as (readonly string[])[], ran: [] as string[], argv: [] as string[], closed: 0, submitted: [] as any[], filled: [] as string[], commands: 0 }
  const pieces: any[] = []
  let wake = () => {}
  const clock = mock.clock(on)
  const root = setup.windows ? 'C:\\Users\\u\\SECRET-parent\\my-project' : '/home/u/SECRET-parent/my-project'
  mock.env(on, { ...(setup.windows ? { OS: 'Windows_NT', SystemRoot: 'C:\\Windows' } : {}), HOME: '/home/u', PATH: '/bin', XDG_RUNTIME_DIR: '/run/u', ANTHROPIC_API_KEY: 'SECRET-key', GITHUB_TOKEN: 'SECRET-token' })
  let program = setup.program ?? true
  on('session.start', (_, e) => ({ cwd: e.cwd }))
  on('session.id', () => ({ value: 'a1' }))
  on('session.root', () => ({ value: root }))
  on('session.info', () => ({ value: { state: { status: setup.info ?? 'busy' } } as any }))
  on('session.state', (_, e) => ({ status: e.status }))
  on('session.end', (_, e) => ({ sessionId: e.sessionId }) as any)
  on('command.register', () => {
    seen.commands++
    if (setup.taken) throw new Error('taken')
    return { value: { command: 'petrunner' } } as any
  })
  on('process.run', async (_, e) => {
    const step = e.argv.at(-1) as string
    seen.ran.push(step)
    seen.argv.push(e.argv.join(' '))
    if (step === 'find' && seen.ran.length === 1) await setup.slow
    if ((step === '0.2' || step === '127.0.0.1') && setup.answers !== undefined) {
      pieces.push(setup.answers === 'want' ? { stream: 'stdout', text: '{"t":"want","state":false,"text":false}\n' } : { exit: { code: 1, signal: null } })
      wake()
    }
    const out = (exitCode: number, stdout = '') => ({ value: { exitCode, stdout, stderr: '', isStdoutTruncated: false, isStderrTruncated: false } })
    if (step === 'find') return program ? out(0, '/home/u/bin/petrunner\n') : out(1)
    if (step === 'info') return setup.published ? out(0, 'Petrunner 0.1.0 from somewhere.\n') : out(3, 'No download is published yet.\n')
    if (step === 'install') program = true
    return out(0)
  })
  on('process.open', (_, e) => {
    seen.opened.push(e.argv)
    return { value: { pid: 1 } }
  })
  on('process.send', (_, e) => {
    seen.sent.push(JSON.parse(e.text))
    return setup.reads === false ? new Promise<never>(() => {}) : { value: undefined }
  })
  on('process.read', async () => {
    while (!pieces.length) await new Promise<void>(done => (wake = done))
    return { value: pieces.shift() }
  })
  on('process.close', () => {
    seen.closed++
    return { value: undefined }
  })
  on('prompt.submit', (_, e) => {
    if (e.origin?.kind !== 'plugin') return { text: e.text }
    seen.submitted.push({ text: e.text, asUser: e.origin.asUser, wait: e.wait })
    return setup.drop ? { drop: 'stopped' } : { text: e.text }
  })
  on('prompt.fill', (_, e) => {
    seen.filled.push(e.text)
    return { isFilled: true, text: e.text, cursor: 0 }
  })
  on('turn.start', (_, e) => ({ turnId: e.turnId }) as any)
  on('turn.complete', (_, e) => ({ text: e.answer }))
  on('tool.call', { tool: 'AskUserQuestion' }, (_, e: any) => ({ result: { questions: e.questions, answers: { [e.questions[0].question]: setup.choose ?? 'No' } } }) as any)
  on('tool.call', () => ({ result: { stdout: 'SECRET-output' } }) as any)

  const settle = () => clock.settle()
  const hers = async (line: object | string) => {
    pieces.push({ stream: 'stdout', text: typeof line === 'string' ? line : `${JSON.stringify(line)}\n` })
    wake()
    await settle()
  }
  const exit = async () => {
    pieces.push({ exit: { code: 0, signal: null } })
    wake()
    await settle()
  }
  await $.session.start({ cwd: '/home/u/SECRET-parent/my-project', surface: interactive ? 'terminal' : null, isInteractive: interactive })
  await settle()

  const typed = (text = 'SECRET-prompt') => $.prompt.submit({ text, origin: { kind: 'composer' }, wait: false })
  const start = (turnId = 't1') => $.turn.start({ turnId, text: 'SECRET-prompt' })
  const end = (answer: string, more: object = {}) => $.turn.complete({ turnId: 't1', answer, durationMs: 1, isAborted: false, reason: 'answer', ...more } as any)
  const bash = (more: object = {}) => $.tool.call({ tool: 'Bash', command: 'cat SECRET-command', ...more } as any)
  const states = () => seen.sent.filter(l => l.t === 'state').map(l => l.e)
  return { seen, hers, exit, settle, typed, start, end, bash, states }
}

test('only the folder name, states and ids leave: no prompt, command, file name, output or helper', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: false })
  await s.typed()
  await s.start()
  await s.bash()
  await $.tool.call({ tool: 'Read', file_path: '/home/u/SECRET-file' } as any)
  await s.bash({ agentId: 'h1' })
  await s.end('SECRET-helper', { agentId: 'h1' })
  await s.end('SECRET-answer')

  expect(JSON.stringify(s.seen.sent)).not.toContain('SECRET')
  expect(JSON.stringify(s.seen.sent)).not.toContain('Bash')
  expect(s.seen.sent[0]).toEqual({ t: 'open', s: 'a1', name: 'my-project' })
  expect(s.states()).toEqual(['idle', 'think', 'run', 'think', 'read', 'think', 'done'])
  expect(s.seen.opened[0]!.slice(0, 2)).toEqual(['/usr/bin/env', '-i'])
  expect(s.seen.opened[0]!.slice(-3)).toEqual(['/home/u/bin/petrunner', 'link', 'claude'])
  expect(s.seen.opened[0]!.join(' ')).not.toContain('SECRET')
})

test('text: true sends the final answer of the main agent, once, within the limits', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: true })
  await s.start()
  await s.end('SECRET-helper', { agentId: 'h1' })
  await s.end('All good.')
  await s.end('All good.')
  expect(s.seen.sent.filter(l => l.t === 'text')).toEqual([{ t: 'text', s: 'a1', text: 'All good.' }])
  expect(s.seen.sent.map(l => l.t).slice(-2)).toEqual(['text', 'state'])

  for (const long of ['a'.repeat(9000), '🐳'.repeat(9000), '\u0001'.repeat(9000), 'x\ud800y']) {
    await s.start()
    await s.end(long)
    const line = s.seen.sent.filter(l => l.t === 'text').at(-1)!
    expect(Array.from(line.text as string).length <= 8000).toBe(true)
    expect(new TextEncoder().encode(JSON.stringify(line)).length <= 32 * 1024).toBe(true)
    expect(JSON.stringify(line)).not.toContain('\\ud800')
  }
})

test('want false: no state and no text; want true: a tool, an approval, a failure in order', async ($, on) => {
  on('tool.call', { tool: 'Write' }, async () => {
    await $.session.state({ status: 'waiting', waitingFor: 'permission prompt' })
    await $.session.state({ status: 'busy' })
    return { result: {} } as any
  })
  const s = await stage($, on)
  await s.start()
  await s.bash()
  await s.end('SECRET-answer')
  expect(s.seen.sent.map(l => l.t)).toEqual(['open'])

  await s.hers('{"t":"want","sta')
  await s.hers('te":true,"text":false}\nnot json\n{"t":"dance"}\n')
  await s.start()
  await $.tool.call({ tool: 'Write', file_path: '/x', content: 'y' } as any)
  await s.end('', { reason: 'error' })
  await s.start()
  await s.end('', { reason: 'aborted', isAborted: true })
  await $.session.state({ status: 'waiting', waitingFor: 'dialog open' })
  await $.session.state({ status: 'idle' })
  expect(s.states()).toEqual(['idle', 'think', 'write', 'wait', 'write', 'think', 'failed', 'think', 'idle'])

  await s.hers({ t: 'want', state: false, text: false })
  await s.start()
  await s.end('SECRET-answer')
  expect(s.states().length).toBe(9)
})

test('a prompt of hers is refused while an approval or question is open', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: false })
  for (const waitingFor of ['permission prompt', 'input needed', 'dialog open'] as const) {
    await $.session.state({ status: 'waiting', waitingFor })
    await s.hers({ t: 'prompt', s: 'a1', id: 1, text: 'yes' })
    expect(s.seen.sent.at(-1)).toEqual({ t: 'took', id: 1, how: 'no' })
    await $.session.state({ status: 'busy' })
  }
  expect(s.seen.submitted).toEqual([])
})

test('a prompt of hers goes in as the words of the person, or is refused', async ($, on) => {
  const s = await stage($, on)
  const took = async (line: object) => {
    await s.hers({ t: 'prompt', s: 'a1', id: 7, ...line })
    return s.seen.sent.at(-1).how
  }
  expect(await took({ text: 'run the tests' })).toBe('sent')
  await s.start()
  expect(await took({ text: 'and the docs' })).toBe('steered')
  expect(s.seen.submitted).toEqual([
    { text: 'run the tests', asUser: true, wait: false },
    { text: 'and the docs', asUser: true, wait: false },
  ])
  for (const bad of [{ text: 'x'.repeat(4001) }, { text: '/clear' }, { text: ' !rm' }, { text: '  ' }, { text: 5 }, { s: 'other', text: 'hi' }]) expect(await took(bad)).toBe('no')
  expect(s.seen.submitted.length).toBe(2)
})

test('a prompt the harness will not take waits in the box', async ($, on) => {
  const s = await stage($, on, { drop: true })
  await s.hers({ t: 'prompt', s: 'a1', id: 2, text: 'hello' })
  expect(s.seen.filled).toEqual(['hello'])
  expect(s.seen.sent.at(-1)).toEqual({ t: 'took', id: 2, how: 'box' })
})

test('the session saying it waits is enough to refuse', async ($, on) => {
  const s = await stage($, on, { info: 'waiting' })
  await s.hers({ t: 'prompt', s: 'a1', id: 3, text: 'yes' })
  expect(s.seen.sent.at(-1)).toEqual({ t: 'took', id: 3, how: 'no' })
  expect(s.seen.submitted).toEqual([])
})

test('a non-interactive session starts nothing', async ($, on) => {
  const s = await stage($, on, {}, false)
  await s.typed()
  await s.start()
  await s.bash()
  await s.end('SECRET-answer')
  await $.session.state({ status: 'busy' })
  expect([s.seen.ran, s.seen.opened, s.seen.sent, s.seen.commands]).toEqual([[], [], [], 0])
})

test('no program: nothing happens and nothing is downloaded unasked', async ($, on) => {
  const s = await stage($, on, { program: false, published: true })
  await s.typed()
  await s.start()
  await s.bash()
  await s.end('done')
  expect([s.seen.ran, s.seen.opened, s.seen.sent]).toEqual([['find'], [], []])
})

const run = ($: Parameters<TestBody>[0]) => $.command.run({ command: 'petrunner', args: '', origin: { kind: 'composer' }, presentation: { isFullscreen: false, columns: 80 } } as any)

test('/petrunner: without a yes nothing is downloaded', async ($, on) => {
  const s = await stage($, on, { program: false, published: true, choose: 'No' })
  expect((await run($)).text).toBe('Nothing was downloaded.')
  expect(s.seen.ran).not.toContain('install')
  expect(s.seen.opened).toEqual([])
})

test('/petrunner: after a yes she is installed and linked', async ($, on) => {
  const s = await stage($, on, { program: false, published: true, choose: 'Download', answers: 'want' })
  expect((await run($)).text).toBe('Petrunner is here.')
  expect(s.seen.ran).toContain('install')
  expect(s.seen.opened.length).toBe(1)
})

test('/petrunner: nothing published means no question and no download', async ($, on) => {
  const s = await stage($, on, { program: false, choose: 'Download' })
  expect((await run($)).text).toBe('No download is published yet.')
  expect(s.seen.ran).not.toContain('install')
})

test('a child that dies is left alone until /petrunner', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: true })
  await s.exit()
  const before = s.seen.sent.length
  await s.typed()
  await s.start()
  await s.bash()
  await s.end('done')
  expect(s.seen.sent.length).toBe(before)
  expect(s.seen.opened.length).toBe(1)
  await run($)
  expect(s.seen.opened.length).toBe(2)
})

test('a child that does not read holds nothing up', async ($, on) => {
  const s = await stage($, on, { reads: false })
  await s.hers({ t: 'want', state: true, text: true })
  await s.typed()
  await s.start()
  await s.bash()
  await s.end('done')
  expect(s.states()).toContain('done')
})

test('after /clear the old session is closed and the new one opened', async ($, on) => {
  const s = await stage($, on)
  await $.session.end({ reason: 'clear', sessionId: 'a1', resume: {} } as any)
  await s.typed()
  expect(s.seen.sent.map(l => l.t)).toEqual(['open', 'close', 'open', 'typed'])
})

test('/petrunner while she is there brings her back and starts no second child', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: false, text: false })
  await run($)
  expect(s.seen.ran).toContain('show')
  expect(s.seen.opened.length).toBe(1)
})

test('a turn that ends with no answer, as after a refused approval, is not done', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: true })
  await s.start()
  await s.end('')
  expect(s.states()).toEqual(['idle', 'think', 'idle'])
})

test('tools side by side: she thinks only when the last one ends', async ($, on) => {
  let release = () => {}
  const held = new Promise<void>(done => (release = done))
  on('tool.call', { tool: 'Bash' }, async () => {
    await held
    return { result: {} } as any
  })
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: false })
  await s.start()
  const long = s.bash()
  await s.settle()
  await $.tool.call({ tool: 'Read', file_path: '/x' } as any)
  expect(s.states()).toEqual(['idle', 'think', 'run', 'read', 'run'])
  await s.end('done')
  await s.start()
  await $.tool.call({ tool: 'Read', file_path: '/x' } as any)
  expect(s.states().slice(-3)).toEqual(['think', 'read', 'think'])
  release()
  await long
})

test('/petrunner says so when she cannot start, and does not run her', async ($, on) => {
  const s = await stage($, on, { answers: 'exit' })
  expect((await run($)).text).toBe('Petrunner could not be started.')
  expect(s.seen.ran).not.toContain('show')
})

test('/petrunner with no live link starts one, waits for her and brings her back', async ($, on) => {
  const s = await stage($, on, { answers: 'want' })
  await s.exit()
  expect((await run($)).text).toBe('Petrunner is here.')
  expect(s.seen.ran.at(-1)).toBe('show')
})

test('every program it runs gets the emptied environment', async ($, on) => {
  const s = await stage($, on, { program: false, published: true, choose: 'Download', answers: 'want' })
  await run($)
  expect(s.seen.ran).toContain('install')
  for (const argv of s.seen.argv) expect(argv.startsWith('/usr/bin/env -i ')).toBe(true)
  expect(s.seen.argv.join(' ')).not.toContain('SECRET')
})

test('the turn of a helper is not the turn of the main agent', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: false })
  await $.turn.start({ turnId: 'h', text: 'x', agentId: 'h1' } as any)
  await s.bash()
  expect(s.states()).toEqual(['idle'])
})

test('typed is said only for a prompt of the person', async ($, on) => {
  const s = await stage($, on)
  await $.prompt.submit({ text: 'x', origin: { kind: 'task-notification' }, wait: false })
  await $.prompt.submit({ text: 'x', origin: { kind: 'peer' }, wait: false })
  expect(s.seen.sent.filter(l => l.t === 'typed')).toEqual([])
})

test('while an approval is open nothing else is said', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: false })
  await s.start()
  await $.session.state({ status: 'waiting', waitingFor: 'permission prompt' })
  await s.bash()
  await s.end('done')
  expect(s.states()).toEqual(['idle', 'think', 'wait'])
})

test('no text for a turn that was stopped or failed', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: true })
  await s.start()
  await s.end('half an answer', { reason: 'aborted', isAborted: true })
  await s.start()
  await s.end('half an answer', { reason: 'error' })
  expect(s.seen.sent.filter(l => l.t === 'text')).toEqual([])
})

test('a dead child is closed, and the next one gets nothing before it asks', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: true })
  await s.exit()
  expect(s.seen.closed).toBe(1)
  const before = s.states().length
  await run($)
  await s.start()
  await s.end('done')
  expect(s.seen.opened.length).toBe(2)
  expect(s.states().length).toBe(before)
})

test('a child that writes a line without end is closed', async ($, on) => {
  const s = await stage($, on)
  await s.hers({ t: 'want', state: true, text: true })
  await s.hers('x'.repeat(33 * 1024))
  expect(s.seen.closed).toBe(1)
})

test('two asks for a link at once start one child', async ($, on) => {
  let release = () => {}
  const s = await stage($, on, { slow: new Promise<void>(done => (release = done)), answers: 'want' })
  const asked = run($)
  await s.settle()
  release()
  await asked
  await s.settle()
  expect(s.seen.opened.length).toBe(1)
})

test('a command name that is taken does not keep her from connecting', async ($, on) => {
  const s = await stage($, on, { taken: true })
  expect(s.seen.opened.length).toBe(1)
})

test('on Windows: get.ps1 and the program by full paths, and no shell', async ($, on) => {
  const s = await stage($, on, { windows: true, program: false, published: true, choose: 'Download', answers: 'want' })
  expect((await run($)).text).toBe('Petrunner is here.')
  expect(s.seen.sent[0]).toEqual({ t: 'open', s: 'a1', name: 'my-project' })
  expect(s.seen.opened[0]).toEqual(['/home/u/bin/petrunner', 'link', 'claude'])
  const scripts = s.seen.argv.filter(a => a.includes('get.ps1'))
  expect(scripts.map(a => a.split(' ').at(-1))).toContain('install')
  for (const argv of scripts) expect(argv.startsWith('C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe -NoProfile -NonInteractive ')).toBe(true)
  expect(s.seen.argv.join(' ')).not.toContain('bash')
  expect(s.seen.argv.join(' ')).not.toContain('SECRET')
})
