import Meting from '@meting/core'

const providers = new Map([
  ['netease', ['music.126.net', 'music.163.com']],
  ['tencent', ['aqqmusic.tc.qq.com', 'qqmusic.tc.qq.com', 'music.qq.com', 'y.qq.com']],
  ['kugou', ['kugou.com', 'kugou.net']],
])
const pattern = /^[a-z\d_-]{1,160}(?:\|[a-z\d_-]{1,160})?$/i
const prefix = '/api/music/'

function permittedUrl(value, domains) {
  try {
    const url = new URL(value)
    if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password || url.port) return null
    if (!domains.some(domain => url.hostname === domain || url.hostname.endsWith(`.${domain}`))) return null
    url.protocol = 'https:'
    return url.href
  } catch {
    return null
  }
}

export function musicApi(req, res, next) {
  const url = new URL(req.url, 'http://localhost')
  if (!url.pathname.startsWith(prefix)) return next()
  void handleMusic(req, res, url)
}

let pending = 0
async function handleMusic(req, res, url) {
  function reply(status, body) {
    if (res.destroyed || res.headersSent) return
    res.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' })
    res.end(JSON.stringify(body))
  }

  if (req.method !== 'GET') return reply(405, { message: '音乐接口只接受 GET 请求。' })
  const operation = url.pathname.slice(prefix.length)
  if (!['search', 'stream'].includes(operation)) return reply(404, { message: '没有这个音乐接口。' })
  const provider = url.searchParams.get('provider')
  if (!providers.has(provider)) return reply(400, { message: '请选择有效的音乐来源。' })
  const searching = operation === 'search'
  const value = url.searchParams.get(searching ? 'q' : 'id')?.trim()
  if (!value || (searching ? value.length > 100 : !pattern.test(value))) {
    return reply(400, { message: searching ? '请输入 1 到 100 个字符的关键词。' : '歌曲编号无效。' })
  }
  if (pending >= 8) return reply(503, { message: '音乐请求较多，请稍后再试。' })

  pending++
  const timer = setTimeout(() => reply(504, { message: '音乐来源响应较慢，请稍后再试。' }), 8000)
  try {
    const meting = new Meting(provider)
    meting.format(true)
    if (searching) {
      const entries = JSON.parse(await meting.search(value, { page: 1, limit: 15 }))
      if (!Array.isArray(entries)) throw new Error('Invalid search response')
      const songs = new Map()
      for (const entry of entries) {
        const id = String(entry.url_id ?? '')
        const title = typeof entry.name === 'string' && entry.name.trim()
        if (!pattern.test(id) || !title || songs.has(id)) continue
        const artist = Array.isArray(entry.artist) ? entry.artist.filter(name => typeof name === 'string').join(' / ') : ''
        songs.set(id, { id, title, artist, provider })
      }
      reply(200, { songs: [...songs.values()].slice(0, 15) })
    } else {
      const audio = JSON.parse(await meting.url(value, 128))
      const src = permittedUrl(audio?.url, providers.get(provider))
      if (src) reply(200, { src })
      else reply(404, { message: '这个来源暂时无法播放该歌曲，可以试试其他版本。' })
    }
  } catch {
    reply(502, { message: '音乐来源暂时连不上，请稍后重试。' })
  } finally {
    clearTimeout(timer)
    pending--
  }
}
