import type { AroundResponse, FileSystemListResponse, SearchResponse, StatusResponse, TailEventPayload } from '../domain/logs'

export type SearchPayload = {
  query: string
  regex: boolean
  caseInsensitive: boolean
  wholeWord: boolean
  limit: number
  cursor: string | null
  fileIds: string[]
  contextBefore: number
  contextAfter: number
}

export type AroundPayload = {
  path: string
  lineNo: number
  offset: number
  compressed: boolean
  before: number
  after: number
}

export type TailPayload = {
  fileId: string
  lines: number
  offset?: number
  nextLineNo?: number
}

export type TailSubscription = {
  close(): void
}

export type LogSearchClient = {
  status(): Promise<StatusResponse>
  search(payload: SearchPayload): Promise<SearchResponse>
  around(payload: AroundPayload): Promise<AroundResponse>
  tail(payload: TailPayload, onTail: (payload: TailEventPayload) => void, onError: () => void): TailSubscription
  listFiles?(path: string): Promise<FileSystemListResponse>
  addFiles?(): Promise<StatusResponse>
  addPaths?(paths: string[], recursive: boolean): Promise<StatusResponse>
  addDirectory?(recursive: boolean): Promise<StatusResponse>
  clearWorkspace?(): Promise<StatusResponse>
  removeFile?(id: string): Promise<StatusResponse>
  removeDirectory?(id: string): Promise<StatusResponse>
  updateDirectory?(payload: {
    id: string
    recursive: boolean
    include: string[]
    exclude: string[]
  }): Promise<StatusResponse>
}

type DesktopGlobal = typeof globalThis & {
  __TAURI_INTERNALS__?: unknown
}

export function isDesktopRuntime(globalObject: DesktopGlobal = globalThis) {
  return Boolean(globalObject.__TAURI_INTERNALS__)
}
