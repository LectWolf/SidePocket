export type DockSide = 'left' | 'right'
export type ThemeMode = 'system' | 'dark' | 'light'
export type EffectiveTheme = 'dark' | 'light'
export type VisibilityPolicy = 'non-fullscreen' | 'desktop-only' | 'hidden'
export type FileOpenMode = 'single' | 'double'
export type UpdateChannel = 'stable' | 'preview'
export type NotificationMode = 'custom' | 'windows'
export type NotificationPosition = 'bottom-right' | 'top-right' | 'bottom-left' | 'top-left'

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
  notificationMode: NotificationMode
  notificationMonitor: string | null
  notificationPosition: NotificationPosition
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

export interface PluginImportPreview {
  sourceDir: string
  manifest: PluginManifest
  alreadyInstalled: boolean
  existingVersion: string | null
  cleanupDir?: string | null
}

export interface PluginSearchItemInput {
  id: string
  title: string
  subtitle?: string
  tag?: string
  keywords?: string[]
  icon?: string
  iconUrl?: string
}

export interface StoredPluginSearchItem {
  cardId: string
  pluginId: string
  cardTitle: string
  id: string
  title: string
  subtitle: string
  tag: string
  keywords: string[]
  icon: string | null
  iconUrl: string | null
}

export interface PluginSearchExecuteEvent {
  cardId: string
  itemId: string
}

export interface NotificationBadge {
  label: string
  color?: string
}

export interface NotificationField {
  label: string
  value: string
}

export interface NotificationAction {
  id: string
  label: string
  primary?: boolean
  danger?: boolean
}

export interface PluginNotificationPayload {
  id?: string
  title: string
  subtitle?: string
  body?: string
  tone?: 'info' | 'success' | 'warning' | 'danger'
  iconUrl?: string
  imageUrl?: string
  badges?: NotificationBadge[]
  fields?: NotificationField[]
  progress?: number
  richHtml?: string
  actions?: NotificationAction[]
  durationMs?: number
  sound?: 'default' | 'chime' | 'alert' | 'none'
}

export interface DispatchedNotification {
  id: string
  pluginId: string
  cardId: string | null
  title: string
  subtitle: string
  body: string
  tone: 'info' | 'success' | 'warning' | 'danger'
  iconUrl: string | null
  imageUrl: string | null
  badges: NotificationBadge[]
  fields: NotificationField[]
  progress: number | null
  richHtml: string | null
  actions: NotificationAction[]
  durationMs: number
  sound: 'default' | 'chime' | 'alert' | 'none'
  createdAtMs: number
}

export interface PluginNotifyActionEvent {
  id: string
  pluginId: string
  cardId: string | null
  actionId: string
}

export interface PluginContextMenuItem {
  id: string
  label: string
  icon?: string
  shortcut?: string
  danger?: boolean
  disabled?: boolean
  divider?: boolean
  header?: boolean
  checked?: boolean
  confirmLabel?: string
}

export interface PluginFormFieldOption {
  label: string
  value: string
}

export interface PluginFormField {
  key: string
  label: string
  type?: 'text' | 'number' | 'select' | 'textarea'
  value?: string | number
  placeholder?: string
  required?: boolean
  options?: PluginFormFieldOption[]
  hint?: string
}

export interface PluginFormModalOptions {
  title: string
  description?: string
  submitLabel?: string
  cancelLabel?: string
  fields: PluginFormField[]
}

export interface DnsRecordResult {
  recordType: string
  name: string
  target: string | null
  port: number | null
  priority: number | null
  weight: number | null
  address: string | null
  text: string | null
  ttl: number
}

export interface TcpConnectResult {
  connId: number
  peerAddr: string
  connectMs: number
}

export interface TcpReadResult {
  dataBase64: string
  eof: boolean
  elapsedMs: number
}

export interface UdpExchangeResult {
  dataBase64: string
  peerAddr: string
  rttMs: number
}

export interface PluginHttpRequest {
  url: string
  method?: string
  headers?: Record<string, string>
  body?: string
  timeoutMs?: number
}

export interface PluginHttpResponse {
  status: number
  bodyText: string
  bodyBase64: string
}

export interface ShellExecResult {
  exitCode: number
  stdout: string
  stderr: string
  timedOut: boolean
}

export interface PluginFsEntry {
  name: string
  path: string
  isDir: boolean
  sizeBytes: number
  modifiedMs: number
}

export type MediaKind = 'image' | 'video' | 'audio' | 'file'

export interface PluginVaultFileInfo {
  fileName: string
  path: string
  sizeBytes: number
  isImage: boolean
  isAnimated?: boolean
  mediaKind: MediaKind
  mime: string
}

export interface PluginPreviewPayload {
  kind: 'image' | 'video' | 'audio' | 'text'
  title: string
  subtitle?: string
  mediaUrl?: string | null
  text?: string | null
  html?: string | null
  filePath?: string | null
  mime?: string | null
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
