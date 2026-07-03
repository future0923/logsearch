import test from 'node:test'
import assert from 'node:assert/strict'

import {
  buildAuthHeaders,
  buildConnectionUrl,
  buildTailUrl,
  CONNECTION_STORAGE_KEY,
  loadConnections,
  normalizeConnection,
  parseStoredConnections,
  saveConnections,
  serializeConnections,
} from '../src/domain/connections.ts'

function memoryStorage(initial = {}) {
  const values = new Map(Object.entries(initial))
  return {
    getItem(key) {
      return values.get(key) ?? null
    },
    setItem(key, value) {
      values.set(key, value)
    },
    values,
  }
}

test('loads default local desktop connection when storage is empty', () => {
  const loaded = loadConnections(memoryStorage())

  assert.equal(loaded.activeId, 'local')
  assert.deepEqual(loaded.connections, [
    {
      id: 'local',
      name: '本机工作台',
      baseUrl: '',
      username: '',
      password: '',
    },
  ])
})

test('normalizes desktop remote connection url and keeps local first', () => {
  const storage = memoryStorage({
    [CONNECTION_STORAGE_KEY]: JSON.stringify({
      activeId: 'remote',
      connections: [
        { id: 'remote', name: '测试服', baseUrl: '192.168.0.10/', username: ' admin ', password: ' secret ' },
      ],
    }),
  })

  assert.deepEqual(loadConnections(storage), {
    activeId: 'remote',
    connections: [
      { id: 'local', name: '本机工作台', baseUrl: '', username: '', password: '' },
      { id: 'remote', name: '测试服', baseUrl: 'http://192.168.0.10', username: 'admin', password: 'secret' },
    ],
  })
})

test('saves normalized desktop connections', () => {
  const storage = memoryStorage()

  saveConnections(storage, {
    activeId: 'remote',
    connections: [
      { id: 'remote', name: '', baseUrl: 'http://10.0.0.8:12457///', username: '', password: '' },
    ],
  })

  assert.equal(
    storage.values.get(CONNECTION_STORAGE_KEY),
    serializeConnections({
      activeId: 'remote',
      connections: [
        { id: 'remote', name: '', baseUrl: 'http://10.0.0.8:12457///', username: '', password: '' },
      ],
    }),
  )
})

test('parses desktop connection file json', () => {
  const source = serializeConnections({
    activeId: 'remote',
    connections: [
      { id: 'remote', name: '测试服', baseUrl: '10.0.0.8:12457', username: '', password: '' },
    ],
  })

  assert.deepEqual(parseStoredConnections(source), {
    activeId: 'remote',
    connections: [
      { id: 'local', name: '本机工作台', baseUrl: '', username: '', password: '' },
      { id: 'remote', name: '测试服', baseUrl: 'http://10.0.0.8:12457', username: '', password: '' },
    ],
  })
})

test('builds remote urls and auth headers for desktop client', () => {
  const connection = normalizeConnection({
    id: 'remote',
    name: '测试服',
    baseUrl: '10.0.0.8:12457',
    username: 'admin',
    password: 'secret',
  })
  const params = new URLSearchParams({ fileId: 'app', lines: '10' })

  assert.equal(buildConnectionUrl(connection, '/api/status'), 'http://10.0.0.8:12457/api/status')
  assert.equal(buildTailUrl(connection, params), 'http://admin:secret@10.0.0.8:12457/api/tail?fileId=app&lines=10')
  assert.deepEqual(buildAuthHeaders(connection), {
    Authorization: 'Basic YWRtaW46c2VjcmV0',
  })
})
