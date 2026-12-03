export type DockSide = 'left' | 'right'
export type ThemeMode = 'system' | 'dark' | 'light'
export type EffectiveTheme = 'dark' | 'light'
export type VisibilityPolicy = 'non-fullscreen' | 'desktop-only' | 'hidden'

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

export interface AppStateSnapshot {
  dockSide: DockSide
  handleYRatio: number
  drawerWidth: number
  drawerOpen: boolean
  drawerPinned: boolean
  hoverToOpen: boolean
  themeMode: ThemeMode
  effectiveTheme: EffectiveTheme
  visibilityPolicy: VisibilityPolicy
  excludedProcesses: string[]
  globalShortcut: string
  launchOnStartup: boolean
  vaultPath: string
  handleSuppressed: boolean
  workspace: WorkspaceData
  recovery: RecoveryReport
}

export interface ContextMenuItem {
  id: string
  label: string
  icon?: unknown
  shortcut?: string
  danger?: boolean
  disabled?: boolean
  divider?: boolean
}
