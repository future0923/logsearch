import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFile } from 'node:fs/promises'

test('http client builds api urls from configured base', async () => {
  const source = await readFile(new URL('../src/api/httpClient.ts', import.meta.url), 'utf8')
  assert.match(source, /apiUrl\(baseUrl, '\/api\/status'\)/)
  assert.match(source, /apiUrl\(baseUrl, '\/api\/search'\)/)
  assert.match(source, /apiUrl\(baseUrl, '\/api\/around'\)/)
})

test('runtime client selects tauri when tauri internals exist', async () => {
  const source = await readFile(new URL('../src/api/index.ts', import.meta.url), 'utf8')
  assert.match(source, /isDesktopRuntime\(\) \? createTauriClient\(\) : createHttpClient\(apiBase\)/)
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
