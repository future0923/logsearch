import type { LogSearchClient } from './client'
import { isDesktopRuntime } from './client'
import { createHttpClient } from './httpClient'
import { createTauriClient } from './tauriClient'

export function createLogSearchClient(apiBase: string): LogSearchClient {
  return isDesktopRuntime() ? createTauriClient() : createHttpClient(apiBase)
}

