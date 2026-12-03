export type DockSide = 'left' | 'right'
export type ThemeMode = 'system' | 'dark' | 'light'
export type EffectiveTheme = 'dark' | 'light'
export type VisibilityPolicy = 'non-fullscreen' | 'desktop-only' | 'hidden'
export type FileOpenMode = 'single' | 'double'
export type UpdateChannel = 'stable' | 'preview'

export interface UpdateCheckResult {
  currentVersion: string
  currentGitSha: string
  currentChannel: string
  latestVersion: string
  latestTag: string
  latestCommit: string
  hasUpdate: boolean
  isPrerelease: boolean
  sourceName: string
  sourceUrl: string
  publishedAt: string
  notes: string
  releaseUrl: string
  installerName: string
  installerSize: number
  installerSha256: string
  installerUrl: string
  installerMirrors: string[]
}

export interface UpdateProgressEvent {
  stage: 'downloading' | 'verifying' | 'installing'
  percent: number
  downloadedBytes: number
  totalBytes: number
  sourceLabel: string
}

export interface MonitorDescriptor {
  name: string
  label: string
  width: number
  height: number
  scale: number
  isPrimary: boolean
}

export interface RunningWindowInfo {
  processName: string
  windowTitle: string
}

export interface SpaceTab {
  id: string
  name: string
}

export interface CardInstance {
  id: string
  spaceId: string
  pluginId: string
  title: string
  viewMode: 'grid' | 'list'
  collapsed: boolean
  config: Record<string, unknown>
}

export interface WorkspaceData {
  schemaVersion: number
  activeSpaceId: string
  spaces: SpaceTab[]
  cards: CardInstance[]
}

export interface BackupSummary {
  id: string
  createdAtMs: number
  reason: string
  cardCount: number
  valid: boolean
}

export interface RecoveryIssue {
  fileName: string
  reason: string
  quarantinedPath: string | null
}

export interface RecoveryReport {
  hasIssues: boolean
  issues: RecoveryIssue[]
  availableBackups: BackupSummary[]
}

export interface FileEntry {
  name: string
  fileName: string
  path: string
  isDir: boolean
  extension: string
  sizeBytes: number
  modifiedMs: number
}

export interface DirectoryListing {
  dirPath: string
  exists: boolean
  entries: FileEntry[]
}

export interface IngestItemResult {
  sourcePath: string
  destPath: string | null
  action: 'moved' | 'copied' | 'shortcut' | 'conflict' | 'skipped' | 'error'
  message: string | null
}

export interface IngestSummary {
  results: IngestItemResult[]
  conflicts: string[]
}

export interface RecentEntry {
  path: string
  name: string
  isDir: boolean
  openedAtMs: number
  openCount: number
}

export interface SearchableFile {
  name: string
  path: string
  isDir: boolean
  cardId: string
  cardTitle: string
  spaceId: string
}

export interface AppStateSnapshot {
  dockSide: DockSide
  dockMonitor: string | null
  monitors: MonitorDescriptor[]
  handleYRatio: number
  drawerWidth: number
  drawerOpen: boolean
  drawerPinned: boolean
  launcherOpen: boolean
  hoverToOpen: boolean
  themeMode: ThemeMode
  effectiveTheme: EffectiveTheme
  visibilityPolicy: VisibilityPolicy
  excludedProcesses: string[]
  globalShortcut: string
  shortcutError: string | null
  launchOnStartup: boolean
  defaultCopyOnDrop: boolean
  fileOpenMode: FileOpenMode
  vaultPath: string
  dataDir: string
  updateChannel: UpdateChannel
  updateCdnUrl: string
  appVersion: string
  buildChannel: string
  gitSha: string
  disabledPlugins: string[]
  handleSuppressed: boolean
  workspace: WorkspaceData
  recovery: RecoveryReport
}

export interface PluginManifest {
  id: string
  name: string
  version: string
  author: string
  description: string
  icon: string
  entry: string
  style: string | null
  permissions: string[]
}

export interface InstalledPluginInfo {
  manifest: PluginManifest
  enabled: boolean
  dirPath: string
  isSample: boolean
  error: string | null
}

export interface PluginBundle {
  manifest: PluginManifest
  jsCode: string
  cssCode: string
}

export interface BuiltinPluginBrief {
  id: string
  name: string
}

export type MediaKind = 'image' | 'video' | 'audio' | 'file'

export interface PluginVaultFileInfo {
  fileName: string
  path: string
  sizeBytes: number
  isImage: boolean
  mediaKind: MediaKind
  mime: string
}

export interface ClipboardPayload {
  kind: 'empty' | 'text' | 'files' | 'image'
  text: string | null
  html: string | null
  paths: string[]
  imageBase64: string | null
}

export interface ClipboardImportResult {
  kind: 'empty' | 'text' | 'files' | 'image'
  files: PluginVaultFileInfo[]
  text: string | null
  html: string | null
}

export interface RichDropPayload {
  type: 'enter' | 'over' | 'leave' | 'drop'
  position: { x: number; y: number }
  kind: string
  paths: string[]
  text: string | null
  html: string | null
  url: string | null
  imageSrc: string | null
  stagedImagePath: string | null
}

export interface PluginDragStartPayload {
  dragKind: 'file' | 'text'
  title: string
  filePath?: string
  isDir?: boolean
  textContent?: string
  htmlContent?: string
  previewUrl?: string
  clientX: number
  clientY: number
  offsetX: number
  offsetY: number
  width: number
  height: number
}

export interface ContextMenuItem {
  id: string
  label: string
  icon?: unknown
  shortcut?: string
  danger?: boolean
  disabled?: boolean
  divider?: boolean
  header?: boolean
  confirmLabel?: string
}

export interface UninstallDirInfo {
  path: string
  exists: boolean
  sizeBytes: number
}

export interface UninstallInfo {
  version: string
  installDir: string
  exePath: string
  installSizeBytes: number
  configDir: UninstallDirInfo
  bootstrapDir: UninstallDirInfo | null
  vaultDir: UninstallDirInfo
  cacheDirs: UninstallDirInfo[]
  totalCacheBytes: number
}

export interface UninstallRequest {
  removeConfig: boolean
  removeVault: boolean
}

export interface UninstallResult {
  installDir: string
  exePath: string
  pendingCacheDirs: string[]
  removedItems: string[]
  warnings: string[]
}

export interface UninstallProgressEvent {
  percent: number
  label: string
}
