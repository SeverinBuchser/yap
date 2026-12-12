import { atom, read, update } from 'claude-code'
import type { EngineInterface as Engine, Register } from 'claude-code'

import type { YapStats } from '../types'

const TICK_MS = 5000

/** The status row's columns from which there's room to spell out "terminal" before its number. */
const WIDE_COLUMNS = 60

const stats = atom({ plugin: 'yap', key: 'status' } as const, null)

let claudePid: string | undefined

let ticking: { cancel(): void } | undefined

/** The yap processes that wait for a Reply and descend from `root`, from `ps` output. */
function countWaits(ps: string, root: string): number {
  const rows = ps
    .split('\n')
    .map(line => line.trim().match(/^(\d+)\s+(\d+)\s+(.*)$/))
    .filter((m): m is RegExpMatchArray => m !== null)
    .map(([, pid = '', ppid = '', command = '']) => ({ pid, ppid, command }))
  const parent = new Map(rows.map(r => [r.pid, r.ppid]))
  const descends = (pid: string): boolean => {
    for (let at: string | undefined = pid, hops = 0; at && hops < 64; at = parent.get(at), hops++) {
      if (at === root) return true
    }
    return false
  }
  return rows.filter(
    r => /(^|\/)yap\s/.test(r.command) && /\s--wait(\s|$)/.test(r.command) && descends(r.pid),
  ).length
}

async function readWaits($: Engine): Promise<number | undefined> {
  if (claudePid === undefined) return undefined
  const ps = await $.process.run(['ps', '-axo', 'pid=,ppid=,command='], { timeoutMs: 5000 }).catch(() => undefined)
  return ps?.exitCode === 0 ? countWaits(ps.stdout, claudePid) : undefined
}

async function refresh($: Engine): Promise<void> {
  const now = await read($, stats)
  if (now === null) return
  const waits = (await readWaits($)) ?? now.waits
  if (waits === now.waits) return
  await update($, stats, s => (s === null ? s : { ...s, waits }))
}

/** Fills in the status row for the session that just started, and keeps its waits fresh. */
async function show($: Engine): Promise<void> {
  const env = await $.process.run(['printenv', 'YAP_TERMINAL']).catch(() => undefined)
  const terminal = env?.exitCode === 0 ? env.stdout.trim() : ''
  ticking?.cancel()
  ticking = undefined
  if (terminal === '') {
    await update($, stats, () => null)
    return
  }

  claudePid = (await $.process.hookEnv()).CLAUDE_PID
  const next_: YapStats = { terminal, waits: (await readWaits($)) ?? 0 }
  await update($, stats, () => next_)
  ticking = $.clock.every(TICK_MS, () => refresh($))
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    const started = await next(e)
    await show($)
    return started
  })

  // A /clear goes on under a new session, whose state starts empty, and raises no `session.start`.
  on('classic.SessionStart', async ($, e, next) => {
    const started = await next(e)
    if (e.source === 'clear') await show($)
    return started
  })

  // A Reply asked for from this session shows at once.
  on('tool.call', { tool: 'Bash' }, async ($, e, next) => {
    const ran = await next(e)
    if (/\byap\b/.test(e.command)) await refresh($)
    return ran
  }).catch(($, e, next) => next(e))

  on('ui.render', { component: 'StatusLine' }, async ($, e, next) => {
    const s = await read($, stats)
    if (s === null || e.props.maxRows < 1) return next(e)

    const { Box, Text } = $.ui.resolve(e)
    const row = (
      <Box key="yap" flexDirection="row">
        <Text color="claude" bold>yap</Text>
        <Text dimColor>{e.props.columns >= WIDE_COLUMNS ? `  terminal #${s.terminal}` : `  #${s.terminal}`}</Text>
        {s.waits > 0 && <Text dimColor>{'   ·   '}</Text>}
        {s.waits > 0 && (
          <Text color="suggestion">{`● ${s.waits === 1 ? 'a Reply' : `${s.waits} Replies`} waiting on you`}</Text>
        )}
      </Box>
    )

    // Keep the person's own statusLine command, with yap's row under it.
    if (e.props.text === null || e.props.maxRows < 2) return row
    return (
      <Box flexDirection="column">
        {await next(e)}
        {row}
      </Box>
    )
  })
}
