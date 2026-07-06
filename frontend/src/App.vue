<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import './App.css'
import { createLogSearchClient } from './api'
import { isDesktopRuntime } from './api/client'
import Icon from './components/Icon.vue'
import PreviewPane from './components/PreviewPane.vue'
import { authenticationChallengeUrl, isAuthenticationChallenge } from './domain/auth'
import {
  loadConnections,
  normalizeConnection,
  parseStoredConnections,
  saveConnections,
  serializeConnections,
  type LogConnection,
} from './domain/connections'
import { buildHighlightRegex, highlightedParts, queryTokens } from './domain/highlight'
import { getStoredTheme, THEME_STORAGE_KEY, toggleTheme, type ThemeMode } from './domain/theme'
import {
  fallbackContext,
  filePickerSelectionLabel,
  filePickerSelectionTitle,
  filterFileSources,
  type FileSystemEntry,
  isCompressedKind,
  resultKey,
  selectAllVisibleFileSources,
  shortPath,
  toggleFileSelection,
  type AroundResponse,
  type ContextLine,
  type DirectorySource,
  type FileSource,
  type LoadDirection,
  type PreviewMode,
  type SearchHit,
  type SearchResponse,
  type StatusResponse,
  type TailEventPayload,
  type TailLine,
} from './domain/logs'
import { isOverlaySelfClick, shouldOpenResultFromClick } from './resultInteraction'

const API_BASE = import.meta.env.VITE_API_BASE ?? ''
const desktopRuntime = isDesktopRuntime()
const initialConnectionState = typeof window === 'undefined'
  ? { activeId: 'local', connections: [] as LogConnection[] }
  : loadConnections(window.localStorage)
const CONTEXT_OPTIONS = [0, 2, 5, 10, 20]
const INITIAL_EXPAND_LINES = 50
const SEARCH_PAGE_SIZE = 20
const COLLAPSIBLE_RESULT_LENGTH = 180
const TAIL_LINE_OPTIONS = [10, 50, 100, 200, 500, 1000]
const MAX_TAIL_LINES = 2000

type PointerPoint = {
  x: number
  y: number
}

type DragDropPayload = {
  type: 'enter' | 'over' | 'drop' | 'leave'
  paths?: string[]
}

type SettingsPanel = 'sources' | 'scanned' | 'connections'
type ConnectionPageMode = 'list' | 'edit' | 'remoteSources'
type SearchTarget = 'local' | 'remote'

const query = ref('')
const theme = ref<ThemeMode>('light')
const regex = ref(false)
const caseInsensitive = ref(true)
const wholeWord = ref(false)
const contextRows = ref(2)
const results = ref<SearchResponse | null>(null)
const selected = ref<number | null>(null)
const loading = ref(false)
const loadingMore = ref(false)
const aroundLoading = ref(false)
const error = ref<string | null>(null)
const previewMode = ref<PreviewMode>('search')
const previewMaximized = ref(false)
const around = ref<AroundResponse | null>(null)
const expandRows = ref(50)
const aroundBefore = ref(INITIAL_EXPAND_LINES)
const aroundAfter = ref(INITIAL_EXPAND_LINES)
const fileSources = ref<FileSource[]>([])
const configuredDirectories = ref<DirectorySource[]>([])
const discoveredFiles = ref<FileSource[]>([])
const discoveredFilesTruncated = ref(false)
const desktopConfigPath = ref('')
const workspaceFileSources = ref<FileSource[]>([])
const workspaceConfiguredDirectories = ref<DirectorySource[]>([])
const workspaceDiscoveredFiles = ref<FileSource[]>([])
const workspaceDiscoveredFilesTruncated = ref(false)
const workspaceConfigPath = ref('')
const activeSettingsPanel = ref<SettingsPanel>('sources')
const selectedFileIds = ref<string[]>([])
const filePickerOpen = ref(false)
const filePickerSearch = ref('')
const desktopDragActive = ref(false)
const desktopImporting = ref(false)
const desktopImportMessage = ref('把日志文件或目录拖进来')
const remoteSourceDraft = ref('')
const remoteBrowserOpen = ref(false)
const remoteBrowserPath = ref('/')
const remoteBrowserParent = ref<string | null>(null)
const remoteBrowserEntries = ref<FileSystemEntry[]>([])
const remoteBrowserLoading = ref(false)
const remoteBrowserError = ref<string | null>(null)
const directoryDrafts = ref<Record<string, {
  recursive: boolean
  include: string
  exclude: string
}>>({})
const workspaceDirectoryDrafts = ref<Record<string, {
  recursive: boolean
  include: string
  exclude: string
}>>({})
const expandedResultKeys = ref<Set<string>>(new Set())
const tailFile = ref<FileSource | null>(null)
const tailInitialLines = ref(10)
const tailLines = ref<TailLine[]>([])
const tailOffset = ref<number | null>(null)
const tailPaused = ref(false)
const tailAutoScroll = ref(true)
const tailMaximized = ref(false)
const tailError = ref<string | null>(null)
const appReady = ref(false)
const authPending = ref(false)
const authMessage = ref('正在验证访问权限')
const connections = ref<LogConnection[]>(initialConnectionState.connections)
const activeConnectionId = ref(initialConnectionState.activeId)
const searchTarget = ref<SearchTarget>('local')
const connectionConfigPath = ref('')
const settingsPanelOpen = ref(false)
const settingsSearch = ref('')
const connectionPageMode = ref<ConnectionPageMode>('list')
const connectionDraft = ref<LogConnection>({
  id: '',
  name: '',
  baseUrl: '',
  username: '',
  password: '',
})
let authChallengeCount = 0

const resultsRef = ref<HTMLElement | null>(null)
const filePickerRef = ref<HTMLDivElement | null>(null)
const filePickerInputRef = ref<HTMLInputElement | null>(null)
const tailViewportRef = ref<HTMLDivElement | null>(null)
let tailEventSource: { close(): void } | null = null
let tailOffsetValue: number | null = null
let tailNextLineNoValue: number | null = null
let activeTailInitialLines = 10
let activeTailSource: 'active' | 'workspace' = 'active'
let resultPointerDown: PointerPoint | null = null
let unlistenDesktopDragDrop: (() => void) | null = null

const selectedHit = computed(() => selected.value === null ? null : results.value?.hits[selected.value] ?? null)
const highlightRegex = computed(() => buildHighlightRegex(query.value, regex.value, caseInsensitive.value, wholeWord.value))
const previewLines = computed(() => {
  if (previewMode.value === 'around' && around.value) return around.value.lines
  if (!selectedHit.value) return []
  return selectedHit.value.context?.length ? selectedHit.value.context : fallbackContext(selectedHit.value)
})
const status = computed(() => {
  if (loading.value) return '正在检索索引'
  if (error.value) return '检索失败'
  if (!results.value) return '就绪'
  return `${results.value.total} 条结果 / ${results.value.elapsedMs} ms`
})
const resultStatus = computed(() => {
  if (!results.value) return null
  return {
    total: results.value.total,
    elapsedMs: results.value.elapsedMs,
  }
})
const tailStatus = computed(() => {
  if (tailOffset.value === null) return '连接中'
  return `${tailLines.value.length} 行`
})
const selectedFileIdSet = computed(() => new Set(selectedFileIds.value))
const selectedFileScopeLabel = computed(() => filePickerSelectionLabel(fileSources.value, selectedFileIds.value))
const selectedFileScopeTitle = computed(() => filePickerSelectionTitle(fileSources.value, selectedFileIds.value))
const filteredFileSources = computed(() => filterFileSources(fileSources.value, filePickerSearch.value))
const allFilesExplicitlySelected = computed(() => (
  filteredFileSources.value.length > 0 && filteredFileSources.value.every((file) => selectedFileIdSet.value.has(file.id))
))
const visibleFileSourceCount = computed(() => filteredFileSources.value.length)
const hotFileCount = computed(() => fileSources.value.filter((file) => file.kind === 'hot').length)
const compressedFileCount = computed(() => fileSources.value.filter((file) => isCompressedKind(file.kind)).length)
const activeDirectoryCount = computed(() => configuredDirectories.value.filter((directory) => directory.exists).length)
const workspaceHotFileCount = computed(() => workspaceFileSources.value.filter((file) => file.kind === 'hot').length)
const workspaceCompressedFileCount = computed(() => workspaceFileSources.value.filter((file) => isCompressedKind(file.kind)).length)
const workspaceActiveDirectoryCount = computed(() => workspaceConfiguredDirectories.value.filter((directory) => directory.exists).length)
const localConnection = computed<LogConnection>(() => (
  connections.value.find((connection) => connection.id === 'local')
  ?? {
    id: 'local',
    name: '本机工作台',
    baseUrl: '',
    username: '',
    password: '',
  }
))
const activeConnection = computed(() => (
  connections.value.find((connection) => connection.id === activeConnectionId.value)
  ?? connections.value[0]
  ?? localConnection.value
))
const remoteConnections = computed(() => connections.value.filter((connection) => connection.id !== 'local'))
const selectedRemoteConnection = computed(() => (
  activeConnection.value.id !== 'local'
    ? activeConnection.value
    : remoteConnections.value[0] ?? null
))
const effectiveConnection = computed(() => ({
  ...(searchTarget.value === 'remote' && selectedRemoteConnection.value
    ? selectedRemoteConnection.value
    : localConnection.value),
  baseUrl: searchTarget.value === 'remote' && selectedRemoteConnection.value
    ? selectedRemoteConnection.value.baseUrl || API_BASE
    : '',
}))
const logSearchClient = computed(() => createLogSearchClient(effectiveConnection.value.id === 'local' ? API_BASE : effectiveConnection.value))
const localWorkbenchActive = computed(() => !desktopRuntime || effectiveConnection.value.id === 'local')
const selectedRemoteConnectionLabel = computed(() => selectedRemoteConnection.value?.baseUrl || API_BASE || '远程服务')
const activeConnectionLabel = computed(() => {
  if (effectiveConnection.value.id === 'local') return desktopRuntime ? '本机工作台' : '同源服务'
  return effectiveConnection.value.baseUrl || API_BASE || '远程服务'
})
const activeSearchTargetName = computed(() => (
  effectiveConnection.value.id === 'local' ? '本机工作台' : effectiveConnection.value.name || '远程连接'
))
const remoteConnectionCount = computed(() => remoteConnections.value.length)
const remoteSearchAvailable = computed(() => remoteConnections.value.length > 0)
const searchTargetLabel = computed(() => (
  searchTarget.value === 'remote' && selectedRemoteConnection.value
    ? selectedRemoteConnection.value.name || '远程连接'
    : '本机'
))

onMounted(() => {
  const storedTheme = getStoredTheme(window.localStorage)
  if (storedTheme) theme.value = storedTheme
  void initializeConnections()
  void bindDesktopDragDrop()
  document.addEventListener('mousedown', closeFilePickerOnOutsideClick)
})

onBeforeUnmount(() => {
  tailEventSource?.close()
  unlistenDesktopDragDrop?.()
  document.removeEventListener('mousedown', closeFilePickerOnOutsideClick)
})

watch(filePickerOpen, async (open) => {
  if (!open) return
  await nextTick()
  filePickerInputRef.value?.focus()
})

watch([tailFile, tailPaused], () => {
  connectTail()
})

watch(activeConnectionId, () => {
  void persistConnections()
  if (searchTarget.value !== 'remote') return
  resetConnectionState()
  void loadStatus()
})

watch(searchTarget, () => {
  resetConnectionState()
  void loadStatus()
})

watch(theme, (value) => {
  window.localStorage.setItem(THEME_STORAGE_KEY, value)
})

watch([tailLines, tailAutoScroll, tailPaused], async () => {
  if (!tailLines.value.length || tailPaused.value || !tailAutoScroll.value) return
  await nextTick()
  const viewport = tailViewportRef.value
  if (viewport) viewport.scrollTop = viewport.scrollHeight
}, { deep: false })

function currentClient() {
  return logSearchClient.value
}

function remoteManagementClient() {
  return createLogSearchClient({
    ...activeConnection.value,
    baseUrl: activeConnection.value.baseUrl || API_BASE,
  })
}

function switchSearchTarget(target: SearchTarget) {
  if (target === 'remote' && !remoteSearchAvailable.value) return
  searchTarget.value = target
}

function workspaceClient() {
  return createLogSearchClient(API_BASE)
}

async function tauriCore() {
  return await import('@tauri-apps/api/core')
}

async function initializeConnections() {
  if (!desktopRuntime) {
    void loadStatus()
    void loadWorkspaceStatus()
    return
  }

  try {
    const tauri = await tauriCore()
    const payload = await tauri.invoke<{ path: string, source: string }>('desktop_load_connections')
    connectionConfigPath.value = payload.path
    const loaded = parseStoredConnections(payload.source)
    connections.value = loaded.connections
    activeConnectionId.value = loaded.activeId
    if (!payload.source) await persistConnections()
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    void loadStatus()
    void loadWorkspaceStatus()
  }
}

async function loadStatus() {
  try {
    const payload = await currentClient().status()
    applyStatus(payload)
    appReady.value = true
    authPending.value = false
  } catch (err) {
    const status = typeof err === 'object' && err !== null && 'status' in err ? Number(err.status) : 0
    if (isAuthenticationChallenge(status)) {
      authPending.value = true
      authMessage.value = '需要登录'
      return
    }
    appReady.value = true
    fileSources.value = []
    configuredDirectories.value = []
    discoveredFiles.value = []
    discoveredFilesTruncated.value = false
  }
}

async function loadRemoteManagementStatus() {
  if (activeConnection.value.id === 'local') return
  try {
    const payload = await remoteManagementClient().status()
    applyStatus(payload)
  } catch (err) {
    fileSources.value = []
    configuredDirectories.value = []
    discoveredFiles.value = []
    discoveredFilesTruncated.value = false
    error.value = err instanceof Error ? err.message : String(err)
  }
}

function applyStatus(payload: {
  fileSources?: FileSource[]
  configuredDirectories?: DirectorySource[]
  discoveredFiles?: FileSource[]
  discoveredFilesTruncated?: boolean
  configured?: boolean
  configPath?: string
}) {
  fileSources.value = payload.fileSources ?? []
  configuredDirectories.value = payload.configuredDirectories ?? []
  discoveredFiles.value = payload.discoveredFiles ?? []
  discoveredFilesTruncated.value = Boolean(payload.discoveredFilesTruncated)
  desktopConfigPath.value = payload.configPath ?? ''
  syncDirectoryDrafts(configuredDirectories.value)
}

function applyWorkspaceStatus(payload: StatusResponse) {
  workspaceFileSources.value = payload.fileSources ?? []
  workspaceConfiguredDirectories.value = payload.configuredDirectories ?? []
  workspaceDiscoveredFiles.value = payload.discoveredFiles ?? []
  workspaceDiscoveredFilesTruncated.value = Boolean(payload.discoveredFilesTruncated)
  workspaceConfigPath.value = payload.configPath ?? ''
  syncWorkspaceDirectoryDrafts(workspaceConfiguredDirectories.value)
}

function buildDirectoryDrafts(
  existingDrafts: Record<string, { recursive: boolean, include: string, exclude: string }>,
  directories: DirectorySource[],
) {
  const next: Record<string, { recursive: boolean, include: string, exclude: string }> = {}
  for (const directory of directories) {
    const existing = existingDrafts[directory.id]
    next[directory.id] = existing ?? {
      recursive: directory.recursive,
      include: (directory.include ?? []).join('\n'),
      exclude: (directory.exclude ?? []).join('\n'),
    }
  }
  return next
}

function syncDirectoryDrafts(directories: DirectorySource[]) {
  const next = buildDirectoryDrafts(directoryDrafts.value, directories)
  directoryDrafts.value = next
}

function syncWorkspaceDirectoryDrafts(directories: DirectorySource[]) {
  const next = buildDirectoryDrafts(workspaceDirectoryDrafts.value, directories)
  workspaceDirectoryDrafts.value = next
}

async function loadWorkspaceStatus() {
  try {
    const payload = await workspaceClient().status()
    applyWorkspaceStatus(payload)
    if (effectiveConnection.value.id === 'local') {
      applyStatus(payload)
    }
  } catch (err) {
    if (effectiveConnection.value.id === 'local') {
      error.value = err instanceof Error ? err.message : String(err)
    }
  }
}

async function persistConnections() {
  const value = {
    activeId: activeConnectionId.value,
    connections: connections.value,
  }
  if (desktopRuntime) {
    const tauri = await tauriCore()
    connectionConfigPath.value = await tauri.invoke<string>('desktop_save_connections', {
      source: serializeConnections(value),
    })
    return
  }
  saveConnections(window.localStorage, {
    activeId: activeConnectionId.value,
    connections: connections.value,
  })
}

function resetConnectionState() {
  tailEventSource?.close()
  tailEventSource = null
  fileSources.value = []
  configuredDirectories.value = []
  discoveredFiles.value = []
  discoveredFilesTruncated.value = false
  desktopConfigPath.value = ''
  selectedFileIds.value = []
  results.value = null
  selected.value = null
  error.value = null
  appReady.value = false
  authPending.value = false
  desktopDragActive.value = false
  desktopImporting.value = false
  desktopImportMessage.value = '把日志文件或目录拖进来'
  resetRemoteBrowser()
  closeTail()
  closePreview()
}

function startNewConnection() {
  connectionDraft.value = {
    id: `conn-${Date.now()}`,
    name: '',
    baseUrl: '',
    username: '',
    password: '',
  }
  connectionPageMode.value = 'edit'
  settingsPanelOpen.value = true
  activeSettingsPanel.value = 'connections'
}

function editConnection(connection: LogConnection) {
  connectionDraft.value = { ...connection }
  connectionPageMode.value = 'edit'
  settingsPanelOpen.value = true
  activeSettingsPanel.value = 'connections'
}

function openSettingsPanel(panel: SettingsPanel = 'sources') {
  activeSettingsPanel.value = panel
  if (panel === 'connections') {
    connectionPageMode.value = 'list'
  }
  settingsPanelOpen.value = true
}

function closeSettingsPanel() {
  settingsPanelOpen.value = false
  settingsSearch.value = ''
  connectionPageMode.value = 'list'
  void loadStatus()
}

function backToConnectionList() {
  connectionPageMode.value = 'list'
}

function openRemoteSources(connection: LogConnection) {
  if (connection.id !== activeConnectionId.value) {
    activeConnectionId.value = connection.id
  }
  connectionPageMode.value = 'remoteSources'
  settingsPanelOpen.value = true
  activeSettingsPanel.value = 'connections'
  if (!remoteBrowserOpen.value) {
    remoteBrowserPath.value = '/'
  }
  void loadRemoteManagementStatus()
}

function openSourceSettingsFromLocalConnection() {
  activeSettingsPanel.value = 'sources'
  connectionPageMode.value = 'list'
}

function saveConnectionDraft() {
  const next = normalizeConnection(connectionDraft.value)
  const existingIndex = connections.value.findIndex((connection) => connection.id === next.id)
  if (existingIndex >= 0) {
    connections.value = connections.value.map((connection, index) => index === existingIndex ? next : connection)
  } else {
    connections.value = [...connections.value, next]
  }
  activeConnectionId.value = next.id
  activeSettingsPanel.value = 'connections'
  connectionPageMode.value = 'list'
  void persistConnections()
}

function removeConnection(connection: LogConnection) {
  if (connection.id === 'local') return
  connections.value = connections.value.filter((item) => item.id !== connection.id)
  if (!remoteConnections.value.length) {
    searchTarget.value = 'local'
  }
  if (activeConnectionId.value === connection.id) {
    activeConnectionId.value = 'local'
  }
  if (connectionDraft.value.id === connection.id) {
    connectionPageMode.value = 'list'
  }
  void persistConnections()
}

function splitPatterns(value: string) {
  return value
    .split(/[\n,]/)
    .map((item) => item.trim())
    .filter(Boolean)
}

function retryAuthentication() {
  authPending.value = false
  authMessage.value = '正在验证访问权限'
  authChallengeCount += 1
  window.location.assign(authenticationChallengeUrl(
    effectiveConnection.value.id === 'local' ? API_BASE : effectiveConnection.value.baseUrl,
    window.location.href,
    String(authChallengeCount),
  ))
}

async function bindDesktopDragDrop() {
  if (!desktopRuntime) return
  try {
    const { getCurrentWebview } = await import('@tauri-apps/api/webview')
    unlistenDesktopDragDrop = await getCurrentWebview().onDragDropEvent((event: { payload: DragDropPayload }) => {
      if (!localWorkbenchActive.value || !currentClient().addPaths) return
      const type = event.payload.type
      if (type === 'enter' || type === 'over') {
        desktopDragActive.value = true
        desktopImportMessage.value = '松开后导入日志'
        return
      }
      desktopDragActive.value = false
      if (type === 'drop') {
        void importDesktopPaths(event.payload.paths ?? [])
      }
    })
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  }
}

async function importDesktopPaths(paths: string[]) {
  const client = currentClient()
  if (!paths.length || !localWorkbenchActive.value || !client.addPaths) return
  error.value = null
  desktopImporting.value = true
  desktopImportMessage.value = `正在导入 ${paths.length} 个路径`
  try {
    const payload = await client.addPaths(paths, true)
    applyStatus(payload)
    desktopImportMessage.value = '已导入，开始搜索'
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
    desktopImportMessage.value = '导入失败'
  } finally {
    desktopImporting.value = false
  }
}

function applyWorkspaceMutation(payload: StatusResponse) {
  applyWorkspaceStatus(payload)
  if (effectiveConnection.value.id === 'local') {
    applyStatus(payload)
  }
}

async function addWorkspaceFiles() {
  const client = workspaceClient()
  if (!client.addFiles) return
  error.value = null
  loading.value = true
  try {
    const payload = await client.addFiles()
    applyWorkspaceMutation(payload)
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    loading.value = false
  }
}

async function addWorkspaceDirectory(recursive = true) {
  const client = workspaceClient()
  if (!client.addDirectory) return
  error.value = null
  loading.value = true
  try {
    const payload = await client.addDirectory(recursive)
    applyWorkspaceMutation(payload)
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    loading.value = false
  }
}

async function addRemoteSourcePath(recursive = false) {
  const client = remoteManagementClient()
  const paths = remoteSourceDraft.value
    .split(/[\n,]/)
    .map((path) => path.trim())
    .filter(Boolean)
  if (activeConnection.value.id === 'local' || !paths.length || !client.addPaths) return
  error.value = null
  loading.value = true
  try {
    const payload = await client.addPaths(paths, recursive)
    applyStatus(payload)
    remoteSourceDraft.value = ''
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    loading.value = false
  }
}

function resetRemoteBrowser() {
  remoteSourceDraft.value = ''
  remoteBrowserOpen.value = false
  remoteBrowserPath.value = '/'
  remoteBrowserParent.value = null
  remoteBrowserEntries.value = []
  remoteBrowserLoading.value = false
  remoteBrowserError.value = null
}

async function loadRemoteDirectory(path = remoteBrowserPath.value) {
  const client = remoteManagementClient()
  if (activeConnection.value.id === 'local' || !client.listFiles) return
  const nextPath = path.trim() || '/'
  remoteBrowserOpen.value = true
  remoteBrowserLoading.value = true
  remoteBrowserError.value = null
  try {
    const payload = await client.listFiles(nextPath)
    remoteBrowserPath.value = payload.path
    remoteBrowserParent.value = payload.parent ?? null
    remoteBrowserEntries.value = payload.entries
  } catch (err) {
    remoteBrowserError.value = err instanceof Error ? err.message : String(err)
  } finally {
    remoteBrowserLoading.value = false
  }
}

function selectRemoteDirectory(path = remoteBrowserPath.value) {
  remoteSourceDraft.value = path
}

function chooseRemoteEntry(entry: FileSystemEntry) {
  if (entry.isDir) {
    void loadRemoteDirectory(entry.path)
    return
  }
  remoteSourceDraft.value = entry.path
}

async function clearDesktopWorkspace() {
  const client = workspaceClient()
  if (!client.clearWorkspace) return
  error.value = null
  loading.value = true
  try {
    const payload = await client.clearWorkspace()
    applyWorkspaceMutation(payload)
    if (effectiveConnection.value.id === 'local') {
      results.value = null
      selected.value = null
      selectedFileIds.value = []
      closeTail()
    }
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    loading.value = false
  }
}

async function removeWorkspaceFile(id: string) {
  const client = workspaceClient()
  if (!client.removeFile) return
  error.value = null
  try {
    applyWorkspaceMutation(await client.removeFile(id))
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  }
}

async function removeDesktopFile(id: string) {
  const client = remoteManagementClient()
  if (activeConnection.value.id === 'local') return
  if (!client.removeFile) return
  error.value = null
  try {
    applyStatus(await client.removeFile(id))
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  }
}

async function removeWorkspaceDirectory(id: string) {
  const client = workspaceClient()
  if (!client.removeDirectory) return
  error.value = null
  try {
    applyWorkspaceMutation(await client.removeDirectory(id))
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  }
}

async function removeDesktopDirectory(id: string) {
  const client = remoteManagementClient()
  if (activeConnection.value.id === 'local') return
  if (!client.removeDirectory) return
  error.value = null
  try {
    applyStatus(await client.removeDirectory(id))
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  }
}

async function saveWorkspaceDirectory(id: string) {
  const client = workspaceClient()
  if (!client.updateDirectory) return
  const draft = workspaceDirectoryDrafts.value[id]
  if (!draft) return
  error.value = null
  try {
    applyWorkspaceMutation(await client.updateDirectory({
      id,
      recursive: draft.recursive,
      include: splitPatterns(draft.include),
      exclude: splitPatterns(draft.exclude),
    }))
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  }
}

async function saveDesktopDirectory(id: string) {
  const client = remoteManagementClient()
  if (activeConnection.value.id === 'local') return
  if (!client.updateDirectory) return
  const draft = directoryDrafts.value[id]
  if (!draft) return
  error.value = null
  try {
    applyStatus(await client.updateDirectory({
      id,
      recursive: draft.recursive,
      include: splitPatterns(draft.include),
      exclude: splitPatterns(draft.exclude),
    }))
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  }
}

function connectTail() {
  tailEventSource?.close()
  tailEventSource = null

  if (!tailFile.value || tailPaused.value) return

  const client = activeTailSource === 'workspace' ? workspaceClient() : currentClient()
  tailEventSource = client.tail({
    fileId: tailFile.value.id,
    lines: activeTailInitialLines,
    offset: tailOffsetValue ?? undefined,
    nextLineNo: tailNextLineNoValue ?? undefined,
  }, (payload: TailEventPayload) => {
    tailOffsetValue = payload.offset
    tailNextLineNoValue = payload.nextLineNo
    tailOffset.value = payload.offset
    if (payload.lines.length) {
      tailLines.value = [...tailLines.value, ...payload.lines].slice(-MAX_TAIL_LINES)
    }
  }, () => {
    tailError.value = 'Tail 连接已中断'
  })
}

function closeFilePickerOnOutsideClick(event: MouseEvent) {
  if (!filePickerOpen.value) return
  if (!filePickerRef.value?.contains(event.target as Node)) {
    filePickerOpen.value = false
  }
}

function selectFileScope(fileId: string) {
  if (fileId === 'all') {
    selectedFileIds.value = selectAllVisibleFileSources(fileSources.value, selectedFileIds.value, filePickerSearch.value)
    return
  }
  selectedFileIds.value = toggleFileSelection(selectedFileIds.value, fileId)
}

function startTail(file: FileSource, source: 'active' | 'workspace' = 'active') {
  activeTailInitialLines = tailInitialLines.value
  activeTailSource = source
  tailFile.value = file
  tailLines.value = []
  tailOffset.value = null
  tailOffsetValue = null
  tailNextLineNoValue = null
  tailPaused.value = false
  tailAutoScroll.value = true
  tailMaximized.value = false
  tailError.value = null
}

function toggleTailPaused() {
  if (tailPaused.value) tailError.value = null
  tailPaused.value = !tailPaused.value
}

function closeTail() {
  tailEventSource?.close()
  tailEventSource = null
  tailFile.value = null
  tailLines.value = []
  tailOffset.value = null
  tailOffsetValue = null
  tailNextLineNoValue = null
  tailPaused.value = false
  tailAutoScroll.value = true
  tailMaximized.value = false
  tailError.value = null
}

async function fetchSearchPage(cursor: string | null) {
  return await currentClient().search({
    query: query.value,
    regex: regex.value,
    caseInsensitive: caseInsensitive.value,
    wholeWord: wholeWord.value,
    limit: SEARCH_PAGE_SIZE,
    cursor,
    fileIds: selectedFileIds.value,
    contextBefore: 0,
    contextAfter: 0,
  })
}

async function runSearch() {
  loading.value = true
  error.value = null
  try {
    const payload = await fetchSearchPage(null)
    results.value = payload
    selected.value = null
    previewMode.value = 'search'
    around.value = null
    expandedResultKeys.value = new Set()
  } catch (err) {
    error.value = err instanceof Error ? err.message : 'Unknown error'
  } finally {
    loading.value = false
  }
}

async function loadMoreResults() {
  if (!results.value?.hasNext || !results.value.nextCursor || loadingMore.value || loading.value) return

  loadingMore.value = true
  error.value = null
  try {
    const current = results.value
    const payload = await fetchSearchPage(current.nextCursor)
    results.value = {
      ...payload,
      hits: [...current.hits, ...payload.hits],
      total: current.hits.length + payload.hits.length,
    }
  } catch (err) {
    error.value = err instanceof Error ? err.message : 'Unknown error'
  } finally {
    loadingMore.value = false
  }
}

async function loadMoreResultsAndScroll() {
  const viewport = resultsRef.value
  const previousScrollHeight = viewport?.scrollHeight ?? 0
  await loadMoreResults()
  requestAnimationFrame(() => {
    const current = resultsRef.value
    if (!current) return
    const addedHeight = current.scrollHeight - previousScrollHeight
    current.scrollBy({ top: Math.max(addedHeight, current.clientHeight * 0.8), behavior: 'smooth' })
  })
}

async function loadAround(
  before = aroundBefore.value,
  after = aroundAfter.value,
  direction: LoadDirection = 'both',
) {
  if (!selectedHit.value || aroundLoading.value) return
  await loadAroundForHit(selectedHit.value, before, after, direction)
}

function activePreviewViewport() {
  return document.querySelector<HTMLDivElement>('.previewOverlay .logViewport')
}

async function loadAroundForHit(
  hit: SearchHit,
  before: number,
  after: number,
  direction: LoadDirection,
) {
  const previousViewport = activePreviewViewport()
  const previousScrollHeight = previousViewport?.scrollHeight ?? 0
  const previousScrollTop = previousViewport?.scrollTop ?? 0
  aroundLoading.value = true
  error.value = null
  try {
    around.value = await currentClient().around({
      path: hit.path,
      lineNo: hit.lineNo,
      offset: hit.offset,
      compressed: isCompressedKind(hit.kind),
      before,
      after,
    })
    aroundBefore.value = before
    aroundAfter.value = after
    previewMode.value = 'around'
    await nextTick()
    const viewport = activePreviewViewport()
    if (!viewport) return
    if (direction === 'before') {
      viewport.scrollTop = viewport.scrollHeight - previousScrollHeight + previousScrollTop
    } else if (direction === 'both') {
      viewport.querySelector('.matchLine')?.scrollIntoView({ block: 'center' })
    }
  } catch (err) {
    error.value = err instanceof Error ? err.message : 'Unknown error'
  } finally {
    aroundLoading.value = false
  }
}

async function scrollResults(direction: 'previous' | 'next') {
  const viewport = resultsRef.value
  if (!viewport) return

  const distance = Math.max(viewport.clientHeight * 0.82, 160)
  if (direction === 'previous') {
    viewport.scrollBy({ top: -distance, behavior: 'smooth' })
    return
  }

  const remaining = viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight
  if (remaining <= 24 && results.value?.hasNext && !loadingMore.value && !loading.value) {
    await loadMoreResultsAndScroll()
    return
  }
  viewport.scrollBy({ top: distance, behavior: 'smooth' })
}

function resetPreviewState() {
  previewMode.value = 'search'
  around.value = null
  aroundBefore.value = INITIAL_EXPAND_LINES
  aroundAfter.value = INITIAL_EXPAND_LINES
}

function selectHit(index: number) {
  const hit = results.value?.hits[index]
  selected.value = index
  previewMaximized.value = false
  resetPreviewState()
  if (hit && contextRows.value > 0) {
    void loadAroundForHit(hit, contextRows.value, contextRows.value, 'both')
  }
}

function toggleResultExpansion(hit: SearchHit) {
  const key = resultKey(hit)
  const next = new Set(expandedResultKeys.value)
  if (next.has(key)) {
    next.delete(key)
  } else {
    next.add(key)
  }
  expandedResultKeys.value = next
}

function selectHitFromKeyboard(event: KeyboardEvent, index: number) {
  if (event.key !== 'Enter' && event.key !== ' ') return
  event.preventDefault()
  selectHit(index)
}

function hasSelectedText() {
  return Boolean(window.getSelection()?.toString())
}

function closePreview() {
  selected.value = null
  previewMaximized.value = false
  resetPreviewState()
}

function closePreviewOnOverlayClick(event: MouseEvent) {
  if (isOverlaySelfClick(event)) closePreview()
}

function closeTailOnOverlayClick(event: MouseEvent) {
  if (isOverlaySelfClick(event)) closeTail()
}

function expandBefore() {
  void loadAround(aroundBefore.value + expandRows.value, aroundAfter.value, 'before')
}

function expandAfter() {
  void loadAround(aroundBefore.value, aroundAfter.value + expandRows.value, 'after')
}

function expandBoth() {
  void loadAround(aroundBefore.value + expandRows.value, aroundAfter.value + expandRows.value, 'both')
}

function openResultFromPointer(event: MouseEvent, index: number) {
  if (!shouldOpenResultFromClick({
    hasTextSelection: hasSelectedText(),
    pointerDown: resultPointerDown,
    pointerUp: { x: event.clientX, y: event.clientY },
  })) {
    return
  }
  selectHit(index)
}

function rememberResultPointer(event: PointerEvent) {
  resultPointerDown = { x: event.clientX, y: event.clientY }
}

function lineParts(line: ContextLine | TailLine | SearchHit) {
  return highlightedParts(line.content, highlightRegex.value)
}

function sourceLabel(file: FileSource) {
  return file.source === 'directory' ? file.directoryId : '文件'
}

function switchTheme() {
  theme.value = toggleTheme(theme.value)
}
</script>

<template>
  <main class="shell" :data-theme="theme">
    <section v-if="!appReady" class="authGate" aria-live="polite">
      <div class="authGatePanel">
        <div class="brandMark">LS</div>
        <strong>{{ authMessage }}</strong>
        <button v-if="authPending" type="button" @click="retryAuthentication">登录</button>
      </div>
    </section>

    <section v-else class="workspace">
      <div class="topBar">
        <header class="appHeader">
          <div class="appIdentity">
            <div class="brandMark">LS</div>
            <div>
              <h1>LogSearch</h1>
              <p>{{ activeSearchTargetName }} · {{ activeConnectionLabel }}</p>
            </div>
          </div>
          <div class="headerActions">
            <div class="searchTargetSwitch" aria-label="搜索目标">
              <button
                type="button"
                :class="{ active: searchTarget === 'local' }"
                @click="switchSearchTarget('local')"
              >
                本机
              </button>
              <button
                type="button"
                :class="{ active: searchTarget === 'remote' }"
                :disabled="!remoteSearchAvailable"
                @click="switchSearchTarget('remote')"
              >
                {{ searchTarget === 'remote' ? searchTargetLabel : '远程' }}
              </button>
            </div>
            <button class="settingsButton" type="button" @click="openSettingsPanel('sources')">
              配置
            </button>
            <button class="themeToggle" type="button" :aria-label="theme === 'light' ? '切换到暗色模式' : '切换到浅色模式'" @click="switchTheme">
              <Icon class="themeToggleIcon" :name="theme === 'light' ? 'moon' : 'sun'" />
              <span>{{ theme === 'light' ? '暗色模式' : '浅色模式' }}</span>
            </button>
          </div>
        </header>

        <section
          v-if="desktopRuntime && localWorkbenchActive"
          class="desktopDropZone"
          :class="{ active: desktopDragActive, importing: desktopImporting }"
          aria-label="日志拖拽导入"
        >
          <div>
            <strong>{{ desktopDragActive ? '松开导入日志' : '拖入日志文件或目录' }}</strong>
            <span>{{ desktopImportMessage }}，支持 .log、.txt 和常见压缩日志</span>
          </div>
          <div class="desktopSetupActions">
            <button type="button" :disabled="loading" @click="addWorkspaceFiles">添加文件</button>
            <button type="button" :disabled="loading" @click="addWorkspaceDirectory(true)">添加目录</button>
            <button v-if="workspaceFileSources.length || workspaceConfiguredDirectories.length" type="button" :disabled="loading" @click="clearDesktopWorkspace">
              清空工作台
            </button>
          </div>
        </section>

        <form class="searchBar" @submit.prevent="runSearch">
          <div class="searchInputWrap">
            <span class="prompt">$</span>
            <div class="queryEditor">
              <div class="queryInputHighlight" aria-hidden="true">
                <span v-for="(token, index) in queryTokens(query)" :key="token + '-' + index">
                  <span v-if="token === 'AND' || token === 'OR'" class="queryOperator">{{ token }}</span>
                  <span v-else-if="token === '(' || token === ')'" class="queryParen">{{ token }}</span>
                  <span v-else>{{ token }}</span>
                </span>
              </div>
              <input
                id="log-query"
                v-model="query"
                placeholder="搜索日志、ID、类名、路径或正则"
                autofocus
              >
            </div>
          </div>
          <button type="submit" :disabled="loading">
            {{ loading ? '检索中' : '检索' }}
          </button>
        </form>
      </div>

      <div class="desktopLayout">
        <section class="workspaceMain">
          <section class="workspacePanel searchWorkspace" aria-label="日志搜索">
            <div class="controls" aria-label="检索选项">
              <label>
                <input v-model="caseInsensitive" type="checkbox">
                忽略大小写
              </label>
              <label>
                <input v-model="wholeWord" type="checkbox">
                全词匹配
              </label>
              <label>
                <input v-model="regex" type="checkbox">
                正则
              </label>
              <label class="selectControl">
                上下文
                <select v-model.number="contextRows">
                  <option v-for="value in CONTEXT_OPTIONS" :key="value" :value="value">
                    {{ value }}
                  </option>
                </select>
              </label>
              <div v-if="fileSources.length" ref="filePickerRef" class="filePickerField">
                <span class="filePickerLabel">文件</span>
                <div class="filePickerControl">
                  <button
                    type="button"
                    class="filePickerTrigger"
                    :class="{ open: filePickerOpen }"
                    aria-haspopup="listbox"
                    :aria-expanded="filePickerOpen"
                    @click="filePickerOpen = !filePickerOpen; filePickerSearch = ''"
                  >
                    <span class="filePickerTriggerText" :title="selectedFileScopeTitle">
                      {{ selectedFileScopeLabel }}
                    </span>
                    <span class="filePickerChevron" aria-hidden="true"><Icon name="chevron-down" /></span>
                  </button>
                  <div v-if="filePickerOpen" class="filePickerMenu">
                    <input
                      ref="filePickerInputRef"
                      v-model="filePickerSearch"
                      class="filePickerSearch"
                      placeholder="搜索文件 ID、路径、类型..."
                      @keydown.escape="filePickerOpen = false"
                    >
                    <div class="filePickerList" role="listbox" aria-label="日志文件">
                      <button
                        type="button"
                        class="filePickerOption"
                        :class="{ selected: allFilesExplicitlySelected }"
                        role="option"
                        :aria-selected="allFilesExplicitlySelected"
                        @click="selectFileScope('all')"
                      >
                        <span class="filePickerOptionMain">
                          <span class="filePickerOptionIcon" :class="{ checked: allFilesExplicitlySelected }" aria-hidden="true"><Icon :name="allFilesExplicitlySelected ? 'check' : 'list'" /></span>
                          <span>全部文件</span>
                        </span>
                        <span class="filePickerOptionMeta">{{ visibleFileSourceCount }} 个来源</span>
                      </button>
                      <button
                        v-for="file in filteredFileSources"
                        :key="file.id"
                        type="button"
                        class="filePickerOption"
                        :class="{ selected: selectedFileIdSet.has(file.id) }"
                        role="option"
                        :aria-selected="selectedFileIdSet.has(file.id)"
                        @click="selectFileScope(file.id)"
                      >
                        <span class="filePickerOptionMain">
                          <span class="filePickerOptionIcon" :class="{ checked: selectedFileIdSet.has(file.id) }" aria-hidden="true"><Icon :name="selectedFileIdSet.has(file.id) ? 'check' : 'file'" /></span>
                          <span class="kindPill" :class="{ compressed: isCompressedKind(file.kind) }">{{ file.kind }}</span>
                          <strong>{{ file.id }}</strong>
                          <span>{{ shortPath(file.path) }}</span>
                        </span>
                        <span class="filePickerOptionMeta" :title="file.path">
                          {{ sourceLabel(file) }} · {{ file.exists ? '就绪' : '缺失' }} · {{ file.path }}
                        </span>
                      </button>
                      <div v-if="!filteredFileSources.length" class="filePickerEmpty">
                        没有匹配 "{{ filePickerSearch }}" 的文件
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            </div>

            <div class="statusLine">
              <span>{{ searchTargetLabel }}搜索</span>
              <span>{{ configuredDirectories.length }} 个目录</span>
              <span>{{ discoveredFiles.length }}{{ discoveredFilesTruncated ? '+' : '' }} 个扫描文件</span>
              <span v-if="desktopRuntime && localWorkbenchActive && desktopConfigPath">工作台已保存</span>
              <span v-if="desktopRuntime && !localWorkbenchActive">远程服务器</span>
              <span v-if="results?.hasNext">还有更多</span>
              <span v-if="selectedHit && selected !== null">{{ selected + 1 }} / {{ results?.hits.length }}</span>
              <span v-if="previewMode === 'around'">{{ previewLines.length }} 行预览</span>
              <span v-if="aroundLoading">正在加载行</span>
            </div>

            <div v-if="error" class="errorPanel">{{ error }}</div>

            <div v-if="desktopRuntime && localWorkbenchActive && !results && !fileSources.length" class="desktopEmpty">
              <strong>把日志拖进窗口就能搜</strong>
              <span>也可以用按钮选择文件或目录；目录默认递归扫描。</span>
              <div class="desktopSetupActions">
                <button type="button" :disabled="loading" @click="addWorkspaceFiles">添加文件</button>
                <button type="button" :disabled="loading" @click="addWorkspaceDirectory(true)">添加目录</button>
              </div>
            </div>

            <div v-if="results" class="resultLayout resultsOnly">
              <section ref="resultsRef" class="results">
                <div v-if="results.hits.length" class="resultsHeader">
                  <span v-if="resultStatus" class="resultStatus">
                    <span>{{ resultStatus.total }} /</span>
                    <span class="resultSpeed">{{ resultStatus.elapsedMs }} ms</span>
                  </span>
                  <span v-else>{{ status }}</span>
                  <div class="resultNav">
                    <button type="button" @click="scrollResults('previous')">上一屏</button>
                    <button type="button" :disabled="loadingMore" @click="scrollResults('next')">
                      {{ loadingMore ? '加载中' : '下一屏' }}
                    </button>
                  </div>
                </div>

                <div v-if="results.hits.length">
                  <div
                    v-for="(hit, index) in results.hits"
                    :key="resultKey(hit)"
                    class="resultRow"
                    :class="{
                      active: index === selected,
                      collapsible: hit.content.length > COLLAPSIBLE_RESULT_LENGTH,
                      collapsed: hit.content.length > COLLAPSIBLE_RESULT_LENGTH && !expandedResultKeys.has(resultKey(hit)),
                    }"
                    role="button"
                    tabindex="0"
                    @pointerdown="rememberResultPointer"
                    @click="openResultFromPointer($event, index)"
                    @keydown="selectHitFromKeyboard($event, index)"
                  >
                    <button
                      v-if="hit.content.length > COLLAPSIBLE_RESULT_LENGTH"
                      class="resultToggle"
                      type="button"
                      :aria-label="expandedResultKeys.has(resultKey(hit)) ? '收起日志行' : '展开日志行'"
                      :title="expandedResultKeys.has(resultKey(hit)) ? '收起' : '展开'"
                      @click.stop="toggleResultExpansion(hit)"
                    >
                      {{ expandedResultKeys.has(resultKey(hit)) ? '⌄' : '›' }}
                    </button>
                    <span v-else class="resultToggleSpacer" aria-hidden="true" />
                    <span class="path">{{ hit.path }}</span>
                    <span class="line">:{{ hit.lineNo }}</span>
                    <code>
                      <span v-for="(part, partIndex) in lineParts(hit)" :key="partIndex">
                        <mark v-if="part.match">{{ part.text }}</mark>
                        <span v-else>{{ part.text }}</span>
                      </span>
                    </code>
                  </div>
                </div>
                <div v-else class="emptyState">
                  <strong>没有结果</strong>
                  <span>换个关键词，或调整筛选条件。</span>
                </div>
              </section>
            </div>
          </section>
        </section>
      </div>
    </section>

    <div
      v-if="settingsPanelOpen"
      class="settingsPage"
      role="region"
      aria-label="配置"
      @keydown.escape="closeSettingsPanel"
    >
      <section class="connectionPanel settingsPanel">
        <div class="connectionPanelHeader">
          <div class="connectionPanelTitle">
            <strong>配置</strong>
            <span>{{ activeSettingsPanel === 'sources' ? '搜索来源' : activeSettingsPanel === 'scanned' ? '已扫描文件' : connectionConfigPath || `${remoteConnectionCount} 个远程节点` }}</span>
          </div>
          <div class="connectionPanelActions">
            <button v-if="activeSettingsPanel === 'connections'" type="button" @click="startNewConnection">新增连接</button>
            <button class="connectionCloseButton" type="button" aria-label="返回搜索" @click="closeSettingsPanel">返回</button>
          </div>
        </div>
        <div class="settingsBody" :class="{ editing: connectionPageMode === 'edit' }">
          <aside class="settingsSidebar" aria-label="配置导航">
            <button class="settingsBackButton" type="button" @click="closeSettingsPanel">
              <Icon class="settingsNavIcon" name="arrow-left" />
              <span>返回应用</span>
            </button>
            <label class="settingsSearchWrap">
              <Icon class="settingsSearchIcon" name="search" />
              <input v-model="settingsSearch" class="settingsSearch" placeholder="搜索设置..." aria-label="搜索设置">
            </label>
            <span class="settingsSectionLabel">工作台</span>
            <button
              v-if="'搜索来源'.includes(settingsSearch.trim()) || !settingsSearch.trim()"
              type="button"
              :class="{ active: activeSettingsPanel === 'sources' }"
              @click="activeSettingsPanel = 'sources'"
            >
              <Icon class="settingsNavIcon" name="folder" />
              <span class="settingsNavText">
                <strong>搜索来源</strong>
              </span>
            </button>
            <button
              v-if="'已扫描文件'.includes(settingsSearch.trim()) || !settingsSearch.trim()"
              type="button"
              :class="{ active: activeSettingsPanel === 'scanned' }"
              @click="activeSettingsPanel = 'scanned'"
            >
              <Icon class="settingsNavIcon" name="list" />
              <span class="settingsNavText">
                <strong>已扫描文件</strong>
              </span>
            </button>
            <span class="settingsSectionLabel">服务</span>
                <button
                  v-if="'连接'.includes(settingsSearch.trim()) || !settingsSearch.trim()"
                  type="button"
                  :class="{ active: activeSettingsPanel === 'connections' }"
                  @click="openSettingsPanel('connections')"
                >
              <Icon class="settingsNavIcon" name="network" />
              <span class="settingsNavText">
                <strong>连接</strong>
              </span>
            </button>
          </aside>

          <div v-if="activeSettingsPanel === 'sources'" class="settingsContent">
            <section class="sourceManager" aria-label="搜索来源">
              <div class="sourceManagerHeader">
                <div>
                  <strong>搜索来源</strong>
                  <span>配置会写回本机工作台，只管理客户端本机索引和文件源。</span>
                </div>
                <span>{{ workspaceConfigPath || desktopConfigPath }}</span>
              </div>
              <div class="sourceManagerGrid">
                <section class="sourceGroup">
                  <div class="sourceGroupTitle">
                    <strong>文件</strong>
                    <button type="button" @click="addWorkspaceFiles">添加文件</button>
                  </div>
                  <div v-if="workspaceFileSources.filter((file) => file.source === 'file').length" class="sourceList">
                    <div
                      v-for="file in workspaceFileSources.filter((item) => item.source === 'file')"
                      :key="file.id"
                      class="sourceItem"
                    >
                      <div>
                        <strong>{{ file.id }}</strong>
                        <span :title="file.path">{{ file.path }}</span>
                      </div>
                      <button class="sourceDeleteButton" type="button" @click="removeWorkspaceFile(file.id)">删除</button>
                    </div>
                  </div>
                  <div v-else class="sourceEmpty">暂无文件源</div>
                </section>

                <section class="sourceGroup">
                  <div class="sourceGroupTitle">
                    <strong>目录</strong>
                    <button type="button" @click="addWorkspaceDirectory(true)">添加目录</button>
                  </div>
                  <div v-if="workspaceConfiguredDirectories.length" class="sourceList">
                    <div v-for="directory in workspaceConfiguredDirectories" :key="directory.id" class="sourceDirectory">
                      <div class="sourceDirectoryHeader">
                        <div>
                          <strong>{{ directory.id }}</strong>
                          <span :title="directory.path">{{ directory.path }}</span>
                        </div>
                        <button class="sourceDeleteButton" type="button" @click="removeWorkspaceDirectory(directory.id)">删除</button>
                      </div>
                      <label class="sourceCheckbox">
                        <input v-model="workspaceDirectoryDrafts[directory.id].recursive" type="checkbox">
                        递归子目录
                      </label>
                      <label>
                        Include
                        <textarea v-model="workspaceDirectoryDrafts[directory.id].include" rows="2" spellcheck="false" />
                      </label>
                      <label>
                        Exclude
                        <textarea v-model="workspaceDirectoryDrafts[directory.id].exclude" rows="2" spellcheck="false" />
                      </label>
                      <button type="button" class="sourceSave" @click="saveWorkspaceDirectory(directory.id)">保存目录配置</button>
                    </div>
                  </div>
                  <div v-else class="sourceEmpty">暂无目录源</div>
                </section>
              </div>
            </section>
          </div>

          <div v-else-if="activeSettingsPanel === 'scanned'" class="settingsContent">
            <section class="watchedPanel" aria-label="已扫描文件">
              <div class="watchedSummary">
                <span>{{ workspaceHotFileCount }} 个实时文件</span>
                <span>{{ workspaceCompressedFileCount }} 个压缩文件</span>
                <span>{{ workspaceActiveDirectoryCount }} 个有效目录</span>
                <label class="tailLineSelect">
                  初始行数
                  <select v-model.number="tailInitialLines">
                    <option v-for="value in TAIL_LINE_OPTIONS" :key="value" :value="value">
                      {{ value }}
                    </option>
                  </select>
                </label>
              </div>
              <div class="watchedTable">
                <div v-for="file in workspaceFileSources" :key="file.id" class="watchedRow">
                  <span :class="file.exists ? 'stateOk' : 'stateMissing'">{{ file.exists ? '就绪' : '缺失' }}</span>
                  <span class="kindPill" :class="{ compressed: isCompressedKind(file.kind) }">{{ file.kind }}</span>
                  <span class="watchedName">{{ file.id }}</span>
                  <span class="watchedSource">{{ sourceLabel(file) }}</span>
                  <span class="watchedPath" :title="file.path">{{ file.path }}</span>
                  <button
                    class="tailButton"
                    type="button"
                    :disabled="!file.exists || file.kind !== 'hot'"
                    @click="startTail(file, 'workspace')"
                  >
                    追踪
                  </button>
                </div>
                <div v-if="!workspaceFileSources.length" class="watchedEmpty">暂无扫描文件</div>
              </div>
            </section>
          </div>

          <div v-else class="settingsContent connectionSettingsContent">
            <section v-if="connectionPageMode === 'list'" class="connectionListPage" aria-label="连接列表">
              <div class="connectionListHeader">
                <div>
                  <strong>连接</strong>
                  <span>共 {{ remoteConnectionCount }} 个远程连接</span>
                </div>
                <button type="button" @click="startNewConnection">新增连接</button>
              </div>

              <div class="connectionCardGrid">
                <article
                  v-for="connection in remoteConnections"
                  :key="connection.id"
                  class="connectionCard"
                  :class="{ active: connection.id === activeConnectionId }"
                >
                  <div class="connectionCardIcon" aria-hidden="true">
                    <Icon name="network" />
                  </div>
                  <div class="connectionCardMain">
                    <div class="connectionCardTitleRow">
                      <strong>{{ connection.name }}</strong>
                    </div>
                    <span>{{ connection.baseUrl || API_BASE || '未配置地址' }}</span>
                    <small>{{ connection.username ? `账号 ${connection.username}` : '无需认证' }}</small>
                  </div>
                  <div class="connectionCardActions">
                    <button type="button" @click="openRemoteSources(connection)">管理</button>
                    <button type="button" @click="editConnection(connection)">编辑</button>
                    <button class="sourceDeleteButton" type="button" @click="removeConnection(connection)">删除</button>
                  </div>
                </article>
                <div v-if="!remoteConnections.length" class="connectionEmpty">
                  <strong>暂无远程连接</strong>
                  <span>新增连接后会显示在这里，本机工作台不作为远程连接展示。</span>
                </div>
              </div>
            </section>

            <section v-else-if="connectionPageMode === 'remoteSources'" class="remoteConnectionSourcePage" aria-label="当前远程服务来源">
              <div class="remoteSourceNav">
                <button type="button" @click="backToConnectionList">
                  <Icon class="settingsNavIcon" name="arrow-left" />
                  返回连接列表
                </button>
                <div>
                  <strong>{{ activeConnection.name || '远程连接' }}</strong>
                  <span>远程服务 · {{ selectedRemoteConnectionLabel }}</span>
                </div>
              </div>

              <section v-if="activeConnection.id !== 'local'" class="remoteConnectionSourceManager" aria-label="当前远程服务来源">
                    <form class="remoteSourcePanel" aria-label="添加远程来源" @submit.prevent="addRemoteSourcePath(false)">
                      <label>
                        远程路径
                        <textarea
                          v-model="remoteSourceDraft"
                          rows="3"
                          spellcheck="false"
                          placeholder="/var/log/app.log&#10;/data/logs"
                        />
                      </label>
                      <div class="remoteSourceActions">
                        <button type="submit" :disabled="loading || !remoteSourceDraft.trim()">添加远程文件</button>
                        <button type="button" :disabled="loading || !remoteSourceDraft.trim()" @click="addRemoteSourcePath(true)">添加远程目录</button>
                        <button type="button" :disabled="remoteBrowserLoading" @click="loadRemoteDirectory(remoteBrowserPath)">
                          浏览远程目录
                        </button>
                      </div>
                    </form>

                    <section v-if="remoteBrowserOpen" class="remoteBrowserPanel" aria-label="浏览远程目录">
                      <div class="remoteBrowserToolbar">
                        <label>
                          当前目录
                          <input
                            v-model="remoteBrowserPath"
                            spellcheck="false"
                            @keydown.enter.prevent="loadRemoteDirectory(remoteBrowserPath)"
                          >
                        </label>
                        <div class="remoteBrowserActions">
                          <button type="button" :disabled="remoteBrowserLoading || !remoteBrowserParent" @click="remoteBrowserParent && loadRemoteDirectory(remoteBrowserParent)">
                            上级
                          </button>
                          <button type="button" :disabled="remoteBrowserLoading" @click="loadRemoteDirectory(remoteBrowserPath)">
                            刷新
                          </button>
                          <button type="button" :disabled="remoteBrowserLoading" @click="selectRemoteDirectory()">
                            选择当前目录
                          </button>
                        </div>
                      </div>
                      <div v-if="remoteBrowserError" class="remoteBrowserError">{{ remoteBrowserError }}</div>
                      <div class="remoteBrowserList" :aria-busy="remoteBrowserLoading">
                        <button
                          v-for="entry in remoteBrowserEntries"
                          :key="entry.path"
                          type="button"
                          class="remoteBrowserRow"
                          @click="chooseRemoteEntry(entry)"
                        >
                          <Icon class="remoteBrowserIcon" :name="entry.isDir ? 'folder' : 'list'" />
                          <span>
                            <strong>{{ entry.name }}</strong>
                            <small>{{ entry.isDir ? '目录' : '文件' }} · {{ entry.path }}</small>
                          </span>
                        </button>
                        <div v-if="remoteBrowserLoading" class="remoteBrowserEmpty">正在读取远程目录</div>
                        <div v-else-if="!remoteBrowserEntries.length" class="remoteBrowserEmpty">当前目录为空</div>
                      </div>
                    </section>

                    <div class="sourceManagerGrid">
                      <section class="sourceGroup">
                        <div class="sourceGroupTitle">
                          <strong>文件</strong>
                        </div>
                        <div v-if="fileSources.filter((file) => file.source === 'file').length" class="sourceList">
                          <div
                            v-for="file in fileSources.filter((item) => item.source === 'file')"
                            :key="file.id"
                            class="sourceItem"
                          >
                            <div>
                              <strong>{{ file.id }}</strong>
                              <span :title="file.path">{{ file.path }}</span>
                            </div>
                            <button class="sourceDeleteButton" type="button" @click="removeDesktopFile(file.id)">删除</button>
                          </div>
                        </div>
                        <div v-else class="sourceEmpty">暂无远程文件源</div>
                      </section>

                      <section class="sourceGroup">
                        <div class="sourceGroupTitle">
                          <strong>目录</strong>
                        </div>
                        <div v-if="configuredDirectories.length" class="sourceList">
                          <div v-for="directory in configuredDirectories" :key="directory.id" class="sourceDirectory">
                            <div class="sourceDirectoryHeader">
                              <div>
                                <strong>{{ directory.id }}</strong>
                                <span :title="directory.path">{{ directory.path }}</span>
                              </div>
                              <button class="sourceDeleteButton" type="button" @click="removeDesktopDirectory(directory.id)">删除</button>
                            </div>
                            <label class="sourceCheckbox">
                              <input v-model="directoryDrafts[directory.id].recursive" type="checkbox">
                              递归子目录
                            </label>
                            <label>
                              Include
                              <textarea v-model="directoryDrafts[directory.id].include" rows="2" spellcheck="false" />
                            </label>
                            <label>
                              Exclude
                              <textarea v-model="directoryDrafts[directory.id].exclude" rows="2" spellcheck="false" />
                            </label>
                            <button type="button" class="sourceSave" @click="saveDesktopDirectory(directory.id)">保存目录配置</button>
                          </div>
                        </div>
                        <div v-else class="sourceEmpty">暂无远程目录源</div>
                      </section>
                    </div>

                    <section class="watchedPanel remoteWatchedPanel" aria-label="当前远程服务已扫描文件">
                      <div class="watchedSummary">
                        <span>{{ hotFileCount }} 个实时文件</span>
                        <span>{{ compressedFileCount }} 个压缩文件</span>
                        <span>{{ activeDirectoryCount }} 个有效目录</span>
                      </div>
                      <div class="watchedTable">
                        <div v-for="file in fileSources" :key="file.id" class="watchedRow">
                          <span :class="file.exists ? 'stateOk' : 'stateMissing'">{{ file.exists ? '就绪' : '缺失' }}</span>
                          <span class="kindPill" :class="{ compressed: isCompressedKind(file.kind) }">{{ file.kind }}</span>
                          <span class="watchedName">{{ file.id }}</span>
                          <span class="watchedSource">{{ sourceLabel(file) }}</span>
                          <span class="watchedPath" :title="file.path">{{ file.path }}</span>
                          <button
                            class="tailButton"
                            type="button"
                            :disabled="!file.exists || file.kind !== 'hot'"
                            @click="startTail(file)"
                          >
                            追踪
                          </button>
                        </div>
                        <div v-if="!fileSources.length" class="watchedEmpty">暂无远程扫描文件</div>
                      </div>
                    </section>
                  </section>
                  <div v-else class="connectionEmpty">
                    <strong>当前是本机工作台</strong>
                    <span>远程来源只在远程连接里管理。</span>
                  </div>
                </section>

                <section v-else class="connectionEditorPage" aria-label="编辑连接">
              <div class="connectionEditorHeader">
                <button type="button" @click="backToConnectionList">
                  <Icon class="settingsNavIcon" name="arrow-left" />
                  返回连接列表
                </button>
                <div>
                  <strong>{{ connectionDraft.id === 'local' ? '本机工作台' : connectionDraft.name || '新连接' }}</strong>
                  <span>{{ connectionDraft.id === 'local' ? '本机模式使用 Mac 客户端工作台配置。' : 'Mac 客户端会通过这个地址读取远程服务器日志。' }}</span>
                </div>
              </div>

              <div v-if="connectionDraft.id === 'local'" class="connectionLocalSummary">
                <div class="connectionLocalHero">
                  <div class="connectionLocalIcon" aria-hidden="true">
                    <Icon name="folder" />
                  </div>
                  <div>
                    <strong>本机工作台</strong>
                    <span>直接使用 Mac 客户端里的日志来源，不需要配置服务器地址、账号或密码。</span>
                  </div>
                </div>
                <dl class="connectionLocalFacts">
                  <div>
                    <dt>服务地址</dt>
                    <dd>{{ activeConnectionLabel }}</dd>
                  </div>
                  <div>
                    <dt>认证方式</dt>
                    <dd>无需认证</dd>
                  </div>
                  <div>
                    <dt>配置文件</dt>
                    <dd>{{ connectionConfigPath || '本地默认配置' }}</dd>
                  </div>
                </dl>
                <div class="connectionLocalActions">
                  <button type="button" @click="openSourceSettingsFromLocalConnection">打开搜索来源</button>
                  <button type="button" @click="backToConnectionList">返回列表</button>
                </div>
              </div>

              <form v-else class="connectionForm" @submit.prevent="saveConnectionDraft">
                <label>
                  名称
                  <input v-model="connectionDraft.name" placeholder="测试服">
                </label>
                <label>
                  地址
                  <input v-model="connectionDraft.baseUrl" placeholder="http://10.0.0.8:12457">
                </label>
                <label>
                  用户
                  <input v-model="connectionDraft.username" placeholder="admin">
                </label>
                <label>
                  密码
                  <input v-model="connectionDraft.password" type="password" placeholder="Basic Auth 密码">
                </label>
                <div class="connectionFormActions">
                  <button type="button" @click="backToConnectionList">取消</button>
                  <button type="submit">保存并连接</button>
                </div>
              </form>
            </section>
          </div>
        </div>
      </section>
    </div>

    <div
      v-if="selectedHit"
      class="previewOverlay"
      :class="{ previewOverlayMaximized: previewMaximized }"
      role="dialog"
      aria-modal="true"
      @click="closePreviewOnOverlayClick"
    >
      <section class="preview previewExpanded" @click.stop>
        <PreviewPane
          :selected-hit="selectedHit"
          :expanded="previewMaximized"
          :preview-lines="previewLines"
          :preview-mode="previewMode"
          :expand-rows="expandRows"
          :around-loading="aroundLoading"
          :around="around"
          :highlight-regex="highlightRegex"
          @close="closePreview"
          @toggle-expanded="previewMaximized = !previewMaximized"
          @load-initial="loadAround(INITIAL_EXPAND_LINES, INITIAL_EXPAND_LINES, 'both')"
          @update-expand-rows="expandRows = $event"
          @expand-before="expandBefore"
          @expand-after="expandAfter"
          @expand-both="expandBoth"
        />
      </section>
    </div>

    <div
      v-if="tailFile"
      class="tailOverlay"
      :class="{ tailOverlayMaximized: tailMaximized }"
      role="dialog"
      aria-modal="true"
      aria-label="实时追踪"
      @click="closeTailOnOverlayClick"
    >
      <section class="tailPanel" @click.stop>
        <div class="tailHeader previewHeader">
          <div class="previewTitle">
            <span class="previewPath" :title="tailFile.path">{{ tailFile.path }}</span>
          </div>
          <div class="tailActions">
            <strong>{{ tailStatus }}</strong>
            <label class="tailToggle">
              <input v-model="tailAutoScroll" type="checkbox">
              <span class="tailToggleTrack" aria-hidden="true">
                <span class="tailToggleThumb" />
              </span>
              自动滚动
            </label>
            <button class="previewActionButton" type="button" @click="toggleTailPaused">
              {{ tailPaused ? '继续' : '暂停' }}
            </button>
            <button
              type="button"
              class="previewActionButton"
              :aria-label="tailMaximized ? '退出全屏' : '全屏'"
              :aria-pressed="tailMaximized"
              :title="tailMaximized ? '退出全屏' : '全屏'"
              @click="tailMaximized = !tailMaximized"
            >
              {{ tailMaximized ? '退出全屏' : '全屏' }}
            </button>
            <button class="previewClose" type="button" aria-label="关闭追踪" title="关闭追踪" @click="closeTail">x</button>
          </div>
        </div>
        <div v-if="tailError" class="tailError">{{ tailError }}</div>
        <div ref="tailViewportRef" class="logViewport tailViewport">
          <div
            v-for="line in tailLines"
            :key="line.lineNo + '-' + line.offset"
            class="logLine"
          >
            <span class="lineNumber">{{ line.lineNo }}</span>
            <code>{{ line.content }}</code>
          </div>
        </div>
      </section>
    </div>
  </main>
</template>
