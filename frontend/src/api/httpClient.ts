import type { AroundResponse, SearchResponse, StatusResponse, TailEventPayload } from '../domain/logs'
import type { AroundPayload, LogSearchClient, SearchPayload, TailPayload, TailSubscription } from './client'

export function apiUrl(baseUrl: string, path: string) {
  return `${baseUrl}${path}`
}

export function createHttpClient(baseUrl: string): LogSearchClient {
  return {
    async status() {
      const response = await fetch(apiUrl(baseUrl, '/api/status'))
      if (!response.ok) throw Object.assign(new Error(`HTTP ${response.status}`), { status: response.status })
      return (await response.json()) as StatusResponse
    },
    async search(payload: SearchPayload) {
      const response = await fetch(apiUrl(baseUrl, '/api/search'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      })
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      return (await response.json()) as SearchResponse
    },
    async around(payload: AroundPayload) {
      const response = await fetch(apiUrl(baseUrl, '/api/around'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      })
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      return (await response.json()) as AroundResponse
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
      const source = new EventSource(apiUrl(baseUrl, `/api/tail?${params.toString()}`))
      source.addEventListener('tail', (event) => {
        onTail(JSON.parse((event as MessageEvent).data) as TailEventPayload)
      })
      source.addEventListener('error', onError)
      return source
    },
  }
}

