export type DockSide = 'left' | 'right'
export type ThemeMode = 'system' | 'dark' | 'light'
export type EffectiveTheme = 'dark' | 'light'
export type VisibilityPolicy = 'non-fullscreen' | 'desktop-only' | 'hidden'
export type FileOpenMode = 'single' | 'double'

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
