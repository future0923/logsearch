import assert from 'node:assert/strict'
import { test } from 'node:test'
import { normalizedDesktopVersion, updateTauriConfigSource } from './set-desktop-version.mjs'

test('normalizedDesktopVersion strips a tag prefix', () => {
  assert.equal(normalizedDesktopVersion('v1.2.3'), '1.2.3')
  assert.equal(normalizedDesktopVersion('1.2.3'), '1.2.3')
})

test('normalizedDesktopVersion rejects invalid version values', () => {
  assert.throws(() => normalizedDesktopVersion('latest'), /Invalid desktop version/)
})

test('updateTauriConfigSource updates only the top-level version field', () => {
  const source = JSON.stringify({
    productName: 'LogSearch',
    version: '0.1.0',
    build: {
      beforeBuildCommand: 'cd ../frontend && npm run build',
    },
  })

  const updated = JSON.parse(updateTauriConfigSource(source, 'v2.3.4'))

  assert.equal(updated.version, '2.3.4')
  assert.equal(updated.productName, 'LogSearch')
  assert.equal(updated.build.beforeBuildCommand, 'cd ../frontend && npm run build')
})
