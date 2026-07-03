export const CONNECTION_STORAGE_KEY = 'log-search-desktop-connections'

export type LogConnection = {
  id: string
  name: string
  baseUrl: string
  username: string
  password: string
}

export type StoredConnections = {
  activeId: string
  connections: LogConnection[]
}

export const defaultConnection: LogConnection = {
  id: 'local',
  name: '本机工作台',
  baseUrl: '',
  username: '',
  password: '',
}

type StorageLike = Pick<Storage, 'getItem' | 'setItem'>

export function normalizeConnection(connection: LogConnection): LogConnection {
  const baseUrl = normalizeBaseUrl(connection.baseUrl)
  return {
    id: connection.id.trim() || crypto.randomUUID(),
    name: connection.name.trim() || '未命名连接',
    baseUrl,
    username: connection.username.trim(),
    password: connection.password.trim(),
  }
}

export function loadConnections(storage: StorageLike): StoredConnections {
  return parseStoredConnections(storage.getItem(CONNECTION_STORAGE_KEY))
}

export function parseStoredConnections(raw: string | null): StoredConnections {
  const fallback: StoredConnections = {
    activeId: defaultConnection.id,
    connections: [defaultConnection],
  }
  if (!raw) return fallback

  try {
    const parsed = JSON.parse(raw) as StoredConnections
    const connections = Array.isArray(parsed.connections)
      ? parsed.connections.map(normalizeConnection)
      : []
    const merged = ensureDefaultConnection(connections)
    const activeId = merged.some((connection) => connection.id === parsed.activeId)
      ? parsed.activeId
      : defaultConnection.id
    return { activeId, connections: merged }
  } catch {
    return fallback
  }
}

export function saveConnections(storage: StorageLike, value: StoredConnections) {
  storage.setItem(CONNECTION_STORAGE_KEY, serializeConnections(value))
}

export function serializeConnections(value: StoredConnections) {
  const connections = ensureDefaultConnection(value.connections.map(normalizeConnection))
  const activeId = connections.some((connection) => connection.id === value.activeId)
    ? value.activeId
    : defaultConnection.id
  return JSON.stringify({ activeId, connections }, null, 2)
}

export function buildConnectionUrl(connection: LogConnection, path: string) {
  const normalizedPath = path.startsWith('/') ? path : `/${path}`
  if (!connection.baseUrl) return normalizedPath
  return `${connection.baseUrl}${normalizedPath}`
}

export function buildAuthHeaders(connection: LogConnection): Record<string, string> {
  if (!connection.username && !connection.password) return {}
  return {
    Authorization: `Basic ${base64Encode(`${connection.username}:${connection.password}`)}`,
  }
}

export function buildTailUrl(connection: LogConnection, params: URLSearchParams) {
  const path = `/api/tail?${params.toString()}`
  if (!connection.baseUrl) return path
  const url = new URL(buildConnectionUrl(connection, '/api/tail'))
  if (connection.username || connection.password) {
    url.username = connection.username
    url.password = connection.password
  }
  url.search = params.toString()
  return url.toString()
}

function normalizeBaseUrl(value: string) {
  const trimmed = value.trim()
  if (!trimmed) return ''
  if (/^https?:\/\//i.test(trimmed)) return trimmed.replace(/\/+$/, '')
  return `http://${trimmed.replace(/\/+$/, '')}`
}

function ensureDefaultConnection(connections: LogConnection[]) {
  const withoutDuplicateLocal = connections.filter((connection) => connection.id !== defaultConnection.id)
  return [defaultConnection, ...withoutDuplicateLocal]
}

function base64Encode(value: string) {
  if (typeof btoa === 'function') return btoa(value)
  const maybeBuffer = (globalThis as unknown as { Buffer?: { from(value: string, encoding: string): { toString(encoding: string): string } } }).Buffer
  return maybeBuffer?.from(value, 'utf8').toString('base64') ?? ''
}
