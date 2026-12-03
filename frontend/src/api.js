export async function request(path, body, signal) {
  let response
  try {
    response = await fetch(`/api${path}`, {
      signal,
      ...(body !== undefined && {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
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
