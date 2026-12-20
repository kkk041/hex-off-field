import { spawn } from 'node:child_process'
import { copyFile, mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { isAbsolute, join, relative, resolve, sep } from 'node:path'
import { createInterface } from 'node:readline'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'

const backend = fileURLToPath(new URL('../backend/', import.meta.url))
const port = Number(process.env.ROOM_WEB_DEV_PORT || 8787)
const api = `http://127.0.0.1:${port}`

function isInside(parent, file) {
  const path = relative(parent, file)
  return path !== '..' && !path.startsWith(`..${sep}`) && !isAbsolute(path)
}

function waitForExit(child) {
  return new Promise((done, fail) => {
    child.once('error', fail)
    child.once('close', code => done(code))
  })
}

export function localUpdates({ manageBackend }) {
  return {
    name: 'hex-local-updates',
    apply: 'serve',
    handleHotUpdate({ file, server }) {
      // Reload the import graph for script changes, including lazy pages and shared exports.
      if (!isInside(server.config.root, file) || !/\.[cm]?jsx?$|\.json$/i.test(file)) return
      server.moduleGraph.invalidateAll()
      server.ws.send({ type: 'full-reload', path: '*' })
      return []
    },
    configureServer(server) {
      const refreshStructure = (event, file) => {
        if (!['add', 'unlink'].includes(event) || !isInside(server.config.root, file)) return
        if (!/\.[cm]?jsx?$|\.css$|\.json$/i.test(file)) return
        server.moduleGraph.invalidateAll()
        server.ws.send({ type: 'full-reload', path: '*' })
      }
      server.watcher.on('all', refreshStructure)
      if (manageBackend && server.httpServer) watchBackend(server)
    },
  }
}

function watchBackend(server) {
  const watchPaths = ['src', 'migrations', 'Cargo.toml', 'Cargo.lock', 'build.rs'].map(file => resolve(backend, file))
  const env = { ...process.env, ROOM_WEB_HOST: '127.0.0.1', ROOM_WEB_PORT: String(port) }
  for (const key of ['ROOM_WEB_PUBLIC_ORIGIN', 'ROOM_WEB_SECURE_COOKIE', 'ROOM_WEB_TRUST_PROXY']) delete env[key]
  const log = server.config.logger
  let timer, build, running, work, directory
  let dirty = false
  let closed = false
  let generation = 0
  let currentBinary

  async function compile() {
    const args = ['build', '--locked', '--bin', 'tongzhuo-backend', '--message-format=json-render-diagnostics']
    if (process.env.HEX_CARGO_CONFIG) args.unshift('--config', process.env.HEX_CARGO_CONFIG)
    build = spawn('cargo', args, { cwd: backend, env, stdio: ['ignore', 'pipe', 'inherit'] })
    const child = build
    const exit = waitForExit(child)
    let executable
    const output = createInterface({ input: child.stdout })
    output.on('line', line => {
      try {
        const event = JSON.parse(line)
        if (event.reason === 'compiler-artifact' && event.target.name === 'tongzhuo-backend' && event.executable) executable = event.executable
        if (event.message?.rendered) process.stderr.write(event.message.rendered)
      } catch {
        process.stdout.write(`${line}\n`)
      }
    })
    try {
      if (await exit !== 0 || !executable) throw new Error('Rust 编译失败，请查看终端输出。')
      return executable
    } finally {
      build = undefined
    }
  }

  async function stopBackend() {
    if (!running) return
    const { child, exit } = running
    running = undefined
    child.kill()
    await exit
  }

  async function startBackend(binary) {
    const child = spawn(binary, [], { cwd: backend, env, stdio: 'inherit' })
    const exit = waitForExit(child).catch(error => log.error(error.message))
    running = { child, exit }
    for (let attempt = 0; attempt < 40; attempt++) {
      if (closed || child.exitCode !== null || child.signalCode || !child.pid) break
      const response = await fetch(`${api}/api/state`, { signal: AbortSignal.timeout(500) }).catch(() => null)
      if (response?.ok && (await response.json().catch(() => null))?.simulationEnabled === true) return
      await delay(125)
    }
    await stopBackend()
    throw new Error(`本地后端未就绪，请检查 ${port} 端口和终端输出。`)
  }

  async function rebuild() {
    log.info('正在编译本地后端…', { timestamp: true })
    const executable = await compile()
    if (closed) return
    directory ??= await mkdtemp(join(tmpdir(), 'hex-dev-'))
    const binary = join(directory, `backend-${++generation}${process.platform === 'win32' ? '.exe' : ''}`)
    // A running Windows executable holds a file lock. Keep Cargo's output replaceable.
    await copyFile(executable, binary)
    await stopBackend()
    if (closed) return
    try {
      await startBackend(binary)
    } catch (error) {
      if (!closed && currentBinary) await startBackend(currentBinary)
      throw error
    }
    const previous = currentBinary
    currentBinary = binary
    if (previous) await rm(previous, { force: true })
    log.info('本地后端已更新，正在刷新浏览器。', { timestamp: true })
    server.ws.send({ type: 'full-reload', path: '*' })
  }

  function schedule() {
    if (closed) return
    dirty = true
    clearTimeout(timer)
    timer = setTimeout(() => {
      if (work) return
      work = (async () => {
        while (dirty && !closed) {
          dirty = false
          try {
            await rebuild()
          } catch (error) {
            if (closed) return
            log.error(error.message, { timestamp: true })
            server.ws.send({ type: 'error', err: { message: error.message, stack: '' } })
          }
        }
      })().finally(() => { work = undefined })
    }, 250)
  }

  server.watcher.add(watchPaths)
  server.watcher.on('all', (event, file) => {
    if (['add', 'change', 'unlink'].includes(event) && watchPaths.some(path => isInside(path, file))) schedule()
  })
  server.httpServer.once('listening', schedule)
  function terminateChildren() {
    closed = true
    clearTimeout(timer)
    build?.kill()
    running?.child.kill()
  }
  process.once('exit', terminateChildren)
  server.httpServer.once('close', () => {
    terminateChildren()
    const exit = running?.exit
    process.removeListener('exit', terminateChildren)
    void Promise.allSettled([work, exit]).then(() => directory && rm(directory, { recursive: true, force: true })).catch(error => log.error(error.message))
  })
}
