import { desktop, request } from './api.js'

export async function requestMusic(path, params, signal) {
  const endpoint = '/music/' + path + '?' + new URLSearchParams(params)
  if (desktop && !import.meta.env.DEV) return request(endpoint, undefined, signal)
  const response = await fetch('/api' + endpoint, { signal })
  const data = await response.json().catch(() => null)
  if (!response.ok || !data) throw new Error(data?.message || '音乐服务暂时不可用。')
  return data
}
