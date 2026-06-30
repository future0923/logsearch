import type { AroundResponse, SearchResponse, StatusResponse, TailEventPayload } from '../domain/logs'
import type { AroundPayload, LogSearchClient, SearchPayload, TailPayload, TailSubscription } from './client'

type TauriCore = {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>
}

async function tauriCore(): Promise<TauriCore> {
  return await import('@tauri-apps/api/core')
}

export function createTauriClient(): LogSearchClient {
  return {
    async status() {
      const tauri = await tauriCore()
      return await tauri.invoke<StatusResponse>('desktop_status')
    },
    async search(payload: SearchPayload) {
      const tauri = await tauriCore()
      return await tauri.invoke<SearchResponse>('desktop_search', { req: payload })
    },
    async around(payload: AroundPayload) {
      const tauri = await tauriCore()
      return await tauri.invoke<AroundResponse>('desktop_around', { req: payload })
    },
    tail(payload: TailPayload, onTail: (payload: TailEventPayload) => void, onError: () => void): TailSubscription {
      let closed = false
      void tauriCore()
        .then((tauri) => tauri.invoke<TailEventPayload>('desktop_tail_snapshot', payload))
        .then((snapshot) => {
          if (!closed) onTail(snapshot)
        })
        .catch(() => {
          if (!closed) onError()
        })
      return {
        close() {
          closed = true
        },
      }
    },
    async addFiles() {
      const tauri = await tauriCore()
      return await tauri.invoke<StatusResponse>('desktop_add_files')
    },
    async addPaths(paths: string[], recursive: boolean) {
      const tauri = await tauriCore()
      return await tauri.invoke<StatusResponse>('desktop_add_paths', { paths, recursive })
    },
    async addDirectory(recursive: boolean) {
      const tauri = await tauriCore()
      return await tauri.invoke<StatusResponse>('desktop_add_directory', { recursive })
    },
    async clearWorkspace() {
      const tauri = await tauriCore()
      return await tauri.invoke<StatusResponse>('desktop_clear_workspace')
    },
    async removeFile(id: string) {
      const tauri = await tauriCore()
      return await tauri.invoke<StatusResponse>('desktop_remove_file', { id })
    },
    async removeDirectory(id: string) {
      const tauri = await tauriCore()
      return await tauri.invoke<StatusResponse>('desktop_remove_directory', { id })
    },
    async updateDirectory(payload) {
      const tauri = await tauriCore()
      return await tauri.invoke<StatusResponse>('desktop_update_directory', payload)
    },
  }
}
