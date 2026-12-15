let token = ''
export async function bootstrap() {
  const data = await request<{ token: string; delivery_enabled: boolean; desktop?: boolean }>(
    '/bootstrap',
  )
  token = data.token
  return data
}
export async function request<T = any>(
  path: string,
  method = 'GET',
  body?: unknown,
  signal?: AbortSignal,
): Promise<T> {
  const response = await fetch(`/api${path}`, {
    method,
    signal,
    headers: {
      'Content-Type': 'application/json',
      ...(method === 'GET' ? {} : { 'X-App-Token': token }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  const data = await response
    .json()
    .catch(() => ({ error: '服务未返回 JSON，请确认 Rust 服务已启动' }))
  if (!response.ok)
    throw new Error(data.error || `请求失败 (${response.status})`)
  return data as T
}
export function utcTime(value: string) {
  return new Date(value.endsWith('Z') ? value : `${value}Z`).toLocaleString(
    'zh-CN',
    { timeZone: 'Asia/Shanghai', hour12: false },
  )
}
