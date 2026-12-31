import { invoke, isTauri } from '@tauri-apps/api/core'
import { abortReason } from './request-timeout.js'

export const desktop = isTauri()

const TAB_KEY = 'bridge-tab'
const errorCopy = new Map([
  ['请求必须使用 JSON。', '这次操作没成功，请刷新后再试。'],
  ['接口不存在。', '当前服务暂不支持此操作，请联系管理员更新服务。'],
])
let tab

function newTabId() {
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), value => value.toString(16).padStart(2, '0')).join('')
}

async function identifyTab() {
  const saved = sessionStorage.getItem(TAB_KEY)
  let id = /^[0-9a-f]{32}$/.test(saved ?? '') ? saved : newTabId()

  if (navigator.locks) {
    // A duplicated tab can inherit sessionStorage. Only its original tab keeps the ID.
    while (!await new Promise((resolve, reject) => {
      navigator.locks.request(TAB_KEY + ':' + id, { ifAvailable: true }, lock => {
        resolve(Boolean(lock))
        if (lock) return new Promise(() => {})
      }).catch(reject)
    })) {
      id = newTabId()
    }
  }
  sessionStorage.setItem(TAB_KEY, id)
  return id
}

export async function requestAvatar(userId, version, signal) {
  tab ??= identifyTab()
  if (desktop) {
    const tabId = await tab
    if (signal?.aborted) throw abortReason(signal)
    const bytes = await invoke('api_avatar', { userId, version, tab: tabId })
    if (signal?.aborted) throw abortReason(signal)
    return new Blob([bytes], { type: 'image/png' })
  }
  const response = await fetch('/api/profile/avatar/' + userId + '/' + version, {
    headers: { 'X-Bridge-Tab': await tab }, signal,
  })
  if (!response.ok || !response.headers.get('content-type')?.startsWith('image/png')) {
    throw new Error('头像暂时无法加载。')
  }
  return response.blob()
}

export async function request(path, body, signal) {
  let response
  let data
  try {
    tab ??= identifyTab()
    const headers = { 'X-Bridge-Tab': await tab }
    if (body !== undefined) headers['Content-Type'] = 'application/json'
    if (desktop) {
      if (signal?.aborted) throw abortReason(signal)
      const native = await invoke('api_request', {
        path, tab: headers['X-Bridge-Tab'], body: body === undefined ? null : JSON.stringify(body),
      })
      if (signal?.aborted) throw abortReason(signal)
      response = { ok: native.status >= 200 && native.status < 300, status: native.status,
        json: async () => JSON.parse(native.body) }
    } else response = await fetch(`/api${path}`, {
      signal,
      headers,
      ...(body !== undefined && {
        method: 'POST',
        body: JSON.stringify(body),
      }),
    })
    data = await response.json().catch(error => {
      if (error instanceof SyntaxError) return null
      throw error
    })
  } catch (error) {
    if (signal?.aborted) error = abortReason(signal)
    if (error.name === 'AbortError') throw error
    if (error.name === 'TimeoutError') throw Object.assign(new Error('服务器还没确认这次操作，正在同步当前选牌。'), { code: 'draftTimeout' })
    throw new Error('暂时连不上服务，请稍后重试。')
  }

  if (!response.ok || !data) {
    if (desktop && response.status === 426 && data?.code === 'DESKTOP_UPDATE_REQUIRED') {
      window.dispatchEvent(new Event('hexofffield-update-required'))
    }
    const message = errorCopy.get(data?.message) ?? data?.message ?? '暂时连不上服务，请稍后重试。'
    throw Object.assign(new Error(message), {
      status: response.status,
      code: data?.code,
      retryAfter: data?.retryAfter,
    })
  }
  return data
}
