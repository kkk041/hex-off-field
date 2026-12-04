const TAB_KEY = 'bridge-tab'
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

export async function request(path, body, signal) {
  let response
  try {
    tab ??= identifyTab()
    const headers = { 'X-Bridge-Tab': await tab }
    if (body !== undefined) headers['Content-Type'] = 'application/json'
    response = await fetch(`/api${path}`, {
      signal,
      headers,
      ...(body !== undefined && {
        method: 'POST',
        body: JSON.stringify(body),
      }),
    })
  } catch (error) {
    if (error.name === 'AbortError') throw error
    throw new Error('暂时连不上服务，请稍后重试。')
  }

  const data = await response.json().catch(() => null)
  if (!response.ok || !data) {
    throw Object.assign(new Error(data?.message ?? '暂时连不上服务，请稍后重试。'), {
      status: response.status,
    })
  }
  return data
}
