import type { AroundResponse, FileSystemListResponse, SearchResponse, StatusResponse, TailEventPayload } from '../domain/logs'
import type { AroundPayload, LogSearchClient, SearchPayload, TailPayload, TailSubscription } from './client'
import { buildAuthHeaders, buildConnectionUrl, buildTailUrl, type LogConnection } from '../domain/connections'

export function apiUrl(baseUrl: string, path: string) {
  return `${baseUrl}${path}`
}

export function createHttpClient(baseUrlOrConnection: string | LogConnection): LogSearchClient {
  const connection: LogConnection = typeof baseUrlOrConnection === 'string'
    ? { id: 'http', name: 'HTTP', baseUrl: baseUrlOrConnection, username: '', password: '' }
    : baseUrlOrConnection
  const requestHeaders = buildAuthHeaders(connection)
  async function postJson<T>(path: string, payload: unknown) {
    const response = await fetch(buildConnectionUrl(connection, path), {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', ...requestHeaders },
      body: JSON.stringify(payload),
    })
    if (!response.ok) throw Object.assign(new Error(`HTTP ${response.status}`), { status: response.status })
    return (await response.json()) as T
  }
  return {
    async status() {
      const response = await fetch(buildConnectionUrl(connection, '/api/status'), {
        headers: requestHeaders,
      })
      if (!response.ok) throw Object.assign(new Error(`HTTP ${response.status}`), { status: response.status })
      return (await response.json()) as StatusResponse
    },
    async search(payload: SearchPayload) {
      return await postJson<SearchResponse>('/api/search', payload)
    },
    async around(payload: AroundPayload) {
      return await postJson<AroundResponse>('/api/around', payload)
    },
    async listFiles(path: string) {
      const params = new URLSearchParams({ path })
      const response = await fetch(buildConnectionUrl(connection, `/api/fs/list?${params}`), {
        headers: requestHeaders,
      })
      if (!response.ok) throw Object.assign(new Error(`HTTP ${response.status}`), { status: response.status })
      return (await response.json()) as FileSystemListResponse
    },
    tail(payload: TailPayload, onTail: (payload: TailEventPayload) => void, onError: () => void): TailSubscription {
      const params = new URLSearchParams({
        fileId: payload.fileId,
        lines: String(payload.lines),
      })
      if (payload.offset !== undefined && payload.nextLineNo !== undefined) {
        params.set('offset', String(payload.offset))
        params.set('nextLineNo', String(payload.nextLineNo))
      }
      const source = new EventSource(buildTailUrl(connection, params))
      source.addEventListener('tail', (event) => {
        onTail(JSON.parse((event as MessageEvent).data) as TailEventPayload)
      })
      source.addEventListener('error', onError)
      return source
    },
    async addPaths(paths: string[], recursive: boolean) {
      return await postJson<StatusResponse>('/api/sources/paths', { paths, recursive })
    },
    async removeFile(id: string) {
      return await postJson<StatusResponse>('/api/sources/files/remove', { id })
    },
    async removeDirectory(id: string) {
      return await postJson<StatusResponse>('/api/sources/directories/remove', { id })
    },
    async updateDirectory(payload) {
      return await postJson<StatusResponse>('/api/sources/directories/update', payload)
    },
  }
}
