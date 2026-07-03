import type { LogSearchClient } from './client'
import { isDesktopRuntime } from './client'
import { createHttpClient } from './httpClient'
import { createTauriClient } from './tauriClient'
import type { LogConnection } from '../domain/connections'

export function createLogSearchClient(apiBaseOrConnection: string | LogConnection): LogSearchClient {
  if (!isDesktopRuntime()) return createHttpClient(apiBaseOrConnection)
  if (typeof apiBaseOrConnection !== 'string' && apiBaseOrConnection.id !== 'local') {
    return createHttpClient(apiBaseOrConnection)
  }
  return createTauriClient()
}
