import assert from 'node:assert/strict'
import { test } from 'node:test'
import { desktopAssetName } from './collect-desktop-release.mjs'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { rootDir } from './collect-desktop-release.mjs'

test('desktopAssetName follows release asset naming convention', () => {
  assert.equal(
    desktopAssetName({
      version: '1.2.3',
      packageSuffix: 'darwin_arm64',
      extension: '.dmg',
    }),
    'log-search-desktop_1.2.3_darwin_arm64.dmg',
  )
})

test('desktopAssetName uses exe for the Windows installer asset', () => {
  assert.equal(
    desktopAssetName({
      version: '1.2.3',
      packageSuffix: 'windows_amd64',
      extension: '.exe',
    }),
    'log-search-desktop_1.2.3_windows_amd64.exe',
  )
})

test('desktop bundle declares app icon resources', async () => {
  const config = JSON.parse(await readFile(
    join(rootDir, 'desktop', 'src-tauri', 'tauri.conf.json'),
    'utf8',
  ))

  assert.ok(config.bundle.icon.includes('icons/icon.icns'))
  assert.ok(config.bundle.icon.includes('icons/icon.ico'))
  assert.ok(config.bundle.icon.includes('icons/icon.png'))
})
