import { createServer } from 'node:http'
import { musicApi } from './music-api.mjs'

createServer((req, res) => musicApi(req, res, () => {
  res.writeHead(404)
  res.end()
})).listen(Number(process.env.HEX_MUSIC_PORT || 8791), process.env.HEX_MUSIC_HOST || '127.0.0.1')
