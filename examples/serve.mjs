// Serves the example app on three local ports. Each port is its own origin, as
// real apps have. With --selftest it also starts the container and checks that
// the bus works and stays locked down.
import { execFileSync, spawn } from 'node:child_process'
import { readFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { connect } from 'node:net'
import { join } from 'node:path'

const here = import.meta.dirname
const reports = []
const DEBUG_PORT = 4899

for (const port of [4801, 4802, 4803]) {
  createServer(async (request, response) => {
    if (request.url.startsWith('/report')) {
      reports.push(request.url)
      return response.end()
    }
    response.setHeader('content-type', 'text/html; charset=utf-8')
    response.end(await readFile(join(here, 'app.html')))
  }).listen(port, '127.0.0.1')
}

if (!process.argv.includes('--selftest')) {
  console.log('Example apps on http://localhost:4801 and :4802. Start an example with `pnpm basic` or `pnpm orders`.')
} else {
  const profile = process.argv.includes('--release') ? 'release' : 'debug'
  const exe = join(here, `../target/${profile}/example-basic` + (process.platform === 'win32' ? '.exe' : ''))
  const container = spawn(exe, [join(here, 'selftest-apps.json')], {
    env: {
      ...process.env,
      DOCKISTA_TRACE: '1',
      DOCKISTA_LAUNCH: 'blotter,chart,rogue,frames',
      // WebView2 would open a debugging port into every app if the container let this through.
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${DEBUG_PORT}`,
    },
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  let trace = ''
  container.stdout.on('data', (chunk) => (trace += chunk))
  container.on('error', (error) => {
    console.error(`Could not start ${exe}: ${error.message}\nBuild it first: pnpm selftest`)
    process.exit(1)
  })

  // Complete "bus {...}" lines only: the last line may still be arriving.
  const sent = () =>
    trace
      .split('\n')
      .slice(0, -1)
      .filter((line) => line.startsWith('bus '))
      .map((line) => JSON.parse(line.slice(4)))

  // What a page outside the bus sent back to its own server: the refusal it got when it
  // tried to send, and how many messages it overheard. Passes if refused and nothing heard.
  const shutOut = (who) => {
    const report = new URLSearchParams(reports.find((url) => url.includes(`who=${who}&`))?.split('?')[1])
    return report.get('heard') === '0' && report.get('refusal')
  }
  const fromBlotter = () => sent().find((e) => e.message.type === 'selftest.blotter')?.message
  const fromChart = () => sent().find((e) => e.message.type === 'selftest.chart')?.message

  // Each check returns its evidence, or nothing while it has not passed.
  const checks = {
    'a message crosses from one origin to another, and the answer names its sender': () => {
      const ack = sent().find((e) => e.from.app === 'chart' && e.message.type === 'selftest.ack')
      return ack && `answer from ${ack.from.app} in window ${ack.from.window}`
    },
    'a hosted app cannot call the container commands': () => fromBlotter()?.launch,
    'a hosted app cannot call the docking commands': () => fromBlotter()?.dock,
    'a message too large to deliver safely is refused': () => fromBlotter()?.tooBig,
    'a page that left its registered origin can neither send nor listen': () => shutOut('escaped'),
    'a third-party iframe inside a hosted app can neither send nor listen': () => shutOut('framed'),
    'an app with frames of its own still receives': () =>
      sent().some((e) => e.from.app === 'frames' && e.message.type === 'selftest.frames') &&
      'the app answered after both of its frames had loaded',
    'only the permissions in the configuration are given': () => {
      const [without, listed] = [fromBlotter(), fromChart()]
      return without?.permission === 'denied' && listed?.permission === 'granted' && 'notifications: denied to blotter, granted to chart'
    },
    'a window that a web app opens has no bridge': () => {
      const popup = reports.find((url) => url.includes('who=popup&'))
      return popup?.includes('bus=undefined') && new URLSearchParams(popup.split('?')[1]).get('bridge')
    },
    'an app with "popups": false cannot open windows': () =>
      fromChart()?.popup === 'refused' && !reports.some((url) => url.includes('who=forbidden')) && 'window.open gave null',
    'a message to one app reaches this app only': () => {
      const heard = new Set(sent().filter((e) => e.message.type === 'selftest.private.heard').map((e) => e.from.app))
      return heard.has('chart') && heard.size === 1 && 'heard by chart, not by frames'
    },
    'an app cannot flood the others': () => {
      const flood = sent().find((e) => e.message.type === 'selftest.flooded')?.message
      return flood?.refused > 0 && `${flood.refused} of 1,000 refused: ${flood.refusal}`
    },
  }

  const deadline = Date.now() + 60_000
  const passed = () => Object.values(checks).every((check) => check())
  while (!passed() && Date.now() < deadline) await new Promise((resolve) => setTimeout(resolve, 250))

  // The windows are up by now, so a debugging port would be listening if it had been opened.
  const portClosed = await new Promise((resolve) => {
    const socket = connect(DEBUG_PORT, '127.0.0.1')
    socket.on('connect', () => resolve(false)).on('error', () => resolve(true))
  })

  // The processes of WebView2 that belong to the container.
  const all = JSON.parse(
    execFileSync('powershell', ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Select-Object ProcessId, ParentProcessId, CommandLine | ConvertTo-Json`], { maxBuffer: 1e8 }),
  )
  const browser = all.find((p) => p.ParentProcessId === container.pid)
  const smartScreen = browser && !/msSmartScreenProtection/.test(browser.CommandLine)
  checks['SmartScreen is on'] = () => smartScreen && 'the browser process was not told to switch it off'

  // Ends all pages, as a crash would. Those of the web apps have to come back.
  const before = sent().filter((e) => e.message.type === 'selftest.blotter').length
  const pages = all.filter((p) => p.ParentProcessId === browser?.ProcessId && p.CommandLine?.includes('--type=renderer'))
  for (const page of pages) process.kill(page.ProcessId)
  checks['a page that crashed is loaded again'] = () =>
    sent().filter((e) => e.message.type === 'selftest.blotter').length > before && 'blotter reported once more after its process was ended'
  const until = Date.now() + 20_000
  while (!checks['a page that crashed is loaded again']() && Date.now() < until) await new Promise((resolve) => setTimeout(resolve, 250))

  container.kill()
  for (const [name, check] of Object.entries(checks)) {
    console.log(`${check() ? 'ok  ' : 'FAIL'} ${name}\n     ${check() || 'no evidence in time'}`)
  }
  console.log(
    `${portClosed ? 'ok  ' : 'FAIL'} an environment variable cannot open a debugging port into the apps\n     port ${DEBUG_PORT} ${portClosed ? 'refused the connection' : 'accepted a connection'}`,
  )
  if (!passed()) console.log(reports, trace.split('\n').filter((line) => !/flood"|fdc3|private|ack"/.test(line)).join('\n'))
  process.exit(passed() && portClosed ? 0 : 1)
}
