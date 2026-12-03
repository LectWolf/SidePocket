export type DockSide = 'left' | 'right'
export type ThemeMode = 'system' | 'dark' | 'light'
export type EffectiveTheme = 'dark' | 'light'
export type VisibilityPolicy = 'non-fullscreen' | 'desktop-only' | 'hidden'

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
  launchOnStartup: boolean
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
