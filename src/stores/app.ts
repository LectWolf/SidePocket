import { defineStore } from 'pinia'
import { ref } from 'vue'
import { ipc } from '@/services/ipc'
import type { AppStateSnapshot, DockSide, ThemeMode, VisibilityPolicy } from '@/types/app'

const DEFAULT_SNAPSHOT: AppStateSnapshot = {
  dockSide: 'right',
  handleYRatio: 0.48,
  drawerWidth: 352,
  drawerOpen: false,
  drawerPinned: false,
  hoverToOpen: false,
  themeMode: 'system',
  effectiveTheme: 'dark',
  visibilityPolicy: 'non-fullscreen',
  launchOnStartup: false,
}

export const useAppStore = defineStore('app', () => {
  const state = ref<AppStateSnapshot>({ ...DEFAULT_SNAPSHOT })
  const initialized = ref(false)
  let unlisten: (() => void) | null = null

  function applySnapshot(snapshot: AppStateSnapshot) {
    state.value = snapshot
    document.documentElement.dataset.theme = snapshot.effectiveTheme
  }

  async function init() {
    if (initialized.value) return
    initialized.value = true

    const snapshot = await ipc.getAppState()
    applySnapshot(snapshot)

    unlisten = await ipc.onStateChanged((next) => {
      applySnapshot(next)
    })
  }

  function dispose() {
    if (unlisten) {
      unlisten()
      unlisten = null
    }
  }

  const openDrawer = () => ipc.openDrawer()
  const closeDrawer = () => ipc.closeDrawer()
  const toggleDrawer = () => ipc.toggleDrawer()
  const setDrawerPinned = (pinned: boolean) => ipc.setDrawerPinned(pinned)
  const setDockSide = (side: DockSide) => ipc.setDockSide(side)
  const setDrawerWidth = (width: number) => ipc.setDrawerWidth(width)
  const setHoverToOpen = (enabled: boolean) => ipc.setHoverToOpen(enabled)
  const setVisibilityPolicy = (policy: VisibilityPolicy) => ipc.setVisibilityPolicy(policy)
  const setLaunchOnStartup = (enabled: boolean) => ipc.setLaunchOnStartup(enabled)
  const setThemeMode = (mode: ThemeMode) => ipc.setThemeMode(mode)
  const openSettings = () => ipc.openSettings()
  const exitApp = () => ipc.exitApp()

  return {
    state,
    init,
    dispose,
    openDrawer,
    closeDrawer,
    toggleDrawer,
    setDrawerPinned,
    setDockSide,
    setDrawerWidth,
    setHoverToOpen,
    setVisibilityPolicy,
    setLaunchOnStartup,
    setThemeMode,
    openSettings,
    exitApp,
  }
})
