import { createReadStream } from 'node:fs'
import { stat } from 'node:fs/promises'
import { defineConfig, loadEnv } from 'vite'
import react from '@vitejs/plugin-react'
import { localUpdates } from './dev-reload.mjs'
import { musicApi } from './music-api.mjs'

function localCollectorDownload() {
  const download = new URL('./data/downloads/HexOffField-Collector.cmd', import.meta.url)
  function installDownload(server) {
    server.middlewares.use(async (request, response, next) => {
      if (request.url !== '/downloads/HexOffField-Collector.cmd' || !['GET', 'HEAD'].includes(request.method)) return next()
      const file = await stat(download).catch(() => null)
      if (!file?.isFile()) {
        response.statusCode = 404
        return response.end()
      }
      response.setHeader('Content-Type', 'application/octet-stream')
      response.setHeader('Content-Length', file.size)
      response.setHeader('Content-Disposition', 'attachment; filename="HexOffField-Collector.cmd"')
      if (request.method === 'HEAD') return response.end()
      const source = createReadStream(download)
      source.on('error', error => response.destroy(error))
      response.on('close', () => source.destroy())
      source.pipe(response)
    })
  }
  return {
    name: 'local-collector-download',
    configureServer: installDownload,
    configurePreviewServer: installDownload,
  }
}

export default defineConfig(({ mode }) => {
  const env = { ...loadEnv(mode, import.meta.dirname, 'ROOM_WEB_'), ...process.env }
  const apiTarget = env.ROOM_WEB_API_TARGET
  const proxy = { '/api': apiTarget || `http://127.0.0.1:${process.env.ROOM_WEB_DEV_PORT || 8787}` }
  const allowedHosts = env.ROOM_WEB_PUBLIC_ORIGIN
    ? [new URL(env.ROOM_WEB_PUBLIC_ORIGIN).hostname]
    : []

  const music = {
    name: 'hex-music-api',
    configureServer(server) { server.middlewares.use(musicApi) },
    configurePreviewServer(server) { server.middlewares.use(musicApi) },
  }
  return {
    plugins: [react(), music, localCollectorDownload(), localUpdates({ manageBackend: !apiTarget })],
    server: {
      host: '127.0.0.1', port: 5173, strictPort: true, proxy, allowedHosts,
      headers: { 'Cache-Control': 'no-store' },
      watch: { usePolling: process.platform === 'win32', interval: 250 },
    },
    preview: { host: '127.0.0.1', port: 4173, strictPort: true, proxy, allowedHosts },
  }
})
