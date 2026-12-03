import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { AppStateSnapshot, DockSide, ThemeMode, VisibilityPolicy } from '@/types/app'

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
  setLaunchOnStartup: (enabled: boolean) =>
    invoke<void>('set_launch_on_startup', { enabled }),
  setThemeMode: (mode: ThemeMode) => invoke<void>('set_theme_mode', { mode }),
  reportSystemTheme: (isDark: boolean) => invoke<void>('report_system_theme', { isDark }),
  dragHandleTo: (screenX: number, screenY: number) =>
    invoke<void>('drag_handle_to', { screenX, screenY }),
  openSettings: () => invoke<void>('open_settings'),
  exitApp: () => invoke<void>('exit_app'),
  onStateChanged: (handler: (snapshot: AppStateSnapshot) => void): Promise<UnlistenFn> =>
    listen<AppStateSnapshot>('app:state-changed', (event) => handler(event.payload)),
}
