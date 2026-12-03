import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  AppStateSnapshot,
  BackupSummary,
  CardInstance,
  DockSide,
  RunningWindowInfo,
  ThemeMode,
  VisibilityPolicy,
} from '@/types/app'

export const ipc = {
  getAppState: () => invoke<AppStateSnapshot>('get_app_state'),
  openDrawer: (fromPointer = false) =>
    invoke<void>('open_drawer', { fromPointer }),
  closeDrawer: () => invoke<void>('close_drawer'),
  toggleDrawer: () => invoke<void>('toggle_drawer'),
  openLauncher: () => invoke<void>('open_launcher'),
  closeLauncher: () => invoke<void>('close_launcher'),
  toggleLauncher: () => invoke<void>('toggle_launcher'),
  setDrawerPinned: (pinned: boolean) => invoke<void>('set_drawer_pinned', { pinned }),
  setDrawerInteractionLocked: (locked: boolean) =>
    invoke<void>('set_drawer_interaction_locked', { locked }),
  setDockSide: (side: DockSide) => invoke<void>('set_dock_side', { side }),
  setDockMonitor: (monitorName: string | null) =>
    invoke<void>('set_dock_monitor', { monitorName }),
  setDrawerWidth: (width: number) => invoke<void>('set_drawer_width', { width }),
  setHoverToOpen: (enabled: boolean) => invoke<void>('set_hover_to_open', { enabled }),
  setVisibilityPolicy: (policy: VisibilityPolicy) =>
    invoke<void>('set_visibility_policy', { policy }),
  setExcludedProcesses: (processes: string[]) =>
    invoke<void>('set_excluded_processes', { processes }),
  listRunningWindows: () => invoke<RunningWindowInfo[]>('list_running_windows'),
  captureWindowProcess: () =>
    invoke<RunningWindowInfo | null>('capture_window_process'),
  setGlobalShortcut: (shortcut: string) =>
    invoke<void>('set_global_shortcut', { shortcut }),
  setLaunchOnStartup: (enabled: boolean) =>
    invoke<void>('set_launch_on_startup', { enabled }),
  setThemeMode: (mode: ThemeMode) => invoke<void>('set_theme_mode', { mode }),
  reportSystemTheme: (isDark: boolean) => invoke<void>('report_system_theme', { isDark }),
  dragHandleTo: () => invoke<void>('drag_handle_to'),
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
  reorderCards: (spaceId: string, orderedCardIds: string[]) =>
    invoke<void>('reorder_cards', { spaceId, orderedCardIds }),
  deleteCard: (cardId: string) =>
    invoke<[CardInstance, number] | null>('delete_card', { cardId }),
  restoreCard: (card: CardInstance, index?: number) =>
    invoke<void>('restore_card', { card, index }),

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
  onLauncherOpened: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>('launcher:opened', () => handler()),
}
