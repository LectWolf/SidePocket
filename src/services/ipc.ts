import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  AppStateSnapshot,
  BackupSummary,
  CardInstance,
  DockSide,
  ThemeMode,
  VisibilityPolicy,
} from '@/types/app'

export const ipc = {
  getAppState: () => invoke<AppStateSnapshot>('get_app_state'),
  openDrawer: () => invoke<void>('open_drawer'),
  closeDrawer: () => invoke<void>('close_drawer'),
  toggleDrawer: () => invoke<void>('toggle_drawer'),
  setDrawerPinned: (pinned: boolean) => invoke<void>('set_drawer_pinned', { pinned }),
  setDockSide: (side: DockSide) => invoke<void>('set_dock_side', { side }),
  setDrawerWidth: (width: number) => invoke<void>('set_drawer_width', { width }),
  setHoverToOpen: (enabled: boolean) => invoke<void>('set_hover_to_open', { enabled }),
  setVisibilityPolicy: (policy: VisibilityPolicy) =>
    invoke<void>('set_visibility_policy', { policy }),
  setExcludedProcesses: (processes: string[]) =>
    invoke<void>('set_excluded_processes', { processes }),
  setGlobalShortcut: (shortcut: string) =>
    invoke<void>('set_global_shortcut', { shortcut }),
  setLaunchOnStartup: (enabled: boolean) =>
    invoke<void>('set_launch_on_startup', { enabled }),
  setThemeMode: (mode: ThemeMode) => invoke<void>('set_theme_mode', { mode }),
  reportSystemTheme: (isDark: boolean) => invoke<void>('report_system_theme', { isDark }),
  dragHandleTo: (screenX: number, screenY: number) =>
    invoke<void>('drag_handle_to', { screenX, screenY }),
  openSettings: () => invoke<void>('open_settings'),
  exitApp: () => invoke<void>('exit_app'),

  // 工作区与卡片管理
  setActiveSpace: (spaceId: string) => invoke<void>('set_active_space', { spaceId }),
  addCard: (
    spaceId: string,
    pluginId: string,
    title: string,
    config?: Record<string, unknown>,
  ) => invoke<CardInstance>('add_card', { spaceId, pluginId, title, config }),
  updateCard: (
    cardId: string,
    patch: {
      title?: string
      viewMode?: 'grid' | 'list'
      collapsed?: boolean
      config?: Record<string, unknown>
    },
  ) => invoke<void>('update_card', { cardId, ...patch }),
  moveCard: (cardId: string, direction: 'up' | 'down') =>
    invoke<void>('move_card', { cardId, direction }),
  deleteCard: (cardId: string) => invoke<void>('delete_card', { cardId }),

  // 备份与异常恢复
  listBackups: () => invoke<BackupSummary[]>('list_backups'),
  createBackup: () => invoke<BackupSummary>('create_backup'),
  restoreBackup: (backupId: string) =>
    invoke<AppStateSnapshot>('restore_backup', { backupId }),
  dismissRecovery: () => invoke<void>('dismiss_recovery'),
  exportBackupDialog: () => invoke<string | null>('export_backup_dialog'),
  importBackupDialog: () => invoke<AppStateSnapshot | null>('import_backup_dialog'),

  onStateChanged: (handler: (snapshot: AppStateSnapshot) => void): Promise<UnlistenFn> =>
    listen<AppStateSnapshot>('app:state-changed', (event) => handler(event.payload)),
}
