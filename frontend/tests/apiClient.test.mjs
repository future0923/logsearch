import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFile } from 'node:fs/promises'

test('http client builds api urls from configured base', async () => {
  const source = await readFile(new URL('../src/api/httpClient.ts', import.meta.url), 'utf8')
  assert.match(source, /buildConnectionUrl\(connection, '\/api\/status'\)/)
  assert.match(source, /postJson<SearchResponse>\('\/api\/search'/)
  assert.match(source, /postJson<AroundResponse>\('\/api\/around'/)
  assert.match(source, /buildConnectionUrl\(connection, `\/api\/fs\/list\?\$\{params\}`\)/)
  assert.match(source, /postJson<StatusResponse>\('\/api\/sources\/paths'/)
  assert.match(source, /postJson<StatusResponse>\('\/api\/sources\/files\/remove'/)
  assert.match(source, /postJson<StatusResponse>\('\/api\/sources\/directories\/remove'/)
  assert.match(source, /postJson<StatusResponse>\('\/api\/sources\/directories\/update'/)
  assert.match(source, /buildAuthHeaders\(connection\)/)
  assert.match(source, /buildTailUrl\(connection, params\)/)
})

test('runtime client can select tauri local or http remote in desktop runtime', async () => {
  const source = await readFile(new URL('../src/api/index.ts', import.meta.url), 'utf8')
  assert.match(source, /!isDesktopRuntime\(\)/)
  assert.match(source, /apiBaseOrConnection\.id !== 'local'/)
  assert.match(source, /return createHttpClient\(apiBaseOrConnection\)/)
  assert.match(source, /return createTauriClient\(\)/)
})

test('tauri client invokes desktop commands', async () => {
  const source = await readFile(new URL('../src/api/tauriClient.ts', import.meta.url), 'utf8')
  assert.match(source, /desktop_status/)
  assert.match(source, /desktop_search/)
  assert.match(source, /desktop_around/)
  assert.match(source, /desktop_tail_snapshot/)
  assert.match(source, /desktop_add_files/)
  assert.match(source, /desktop_add_paths/)
  assert.match(source, /desktop_add_directory/)
  assert.match(source, /desktop_clear_workspace/)
  assert.match(source, /desktop_remove_file/)
  assert.match(source, /desktop_remove_directory/)
  assert.match(source, /desktop_update_directory/)
})
