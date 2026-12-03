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
  hoverToOpen: true,
  themeMode: 'system',
  effectiveTheme: 'dark',
  visibilityPolicy: 'non-fullscreen',
  excludedProcesses: [],
  globalShortcut: 'Alt+Space',
  launchOnStartup: false,
  vaultPath: '',
  handleSuppressed: false,
  workspace: {
    schemaVersion: 1,
    activeSpaceId: 'common',
    spaces: [
      { id: 'common', name: '常用空间' },
      { id: 'work', name: '工作台' },
    ],
    cards: [],
  },
  recovery: {
    hasIssues: false,
    issues: [],
    availableBackups: [],
  },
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
  const setExcludedProcesses = (processes: string[]) => ipc.setExcludedProcesses(processes)
  const setGlobalShortcut = (shortcut: string) => ipc.setGlobalShortcut(shortcut)
  const setLaunchOnStartup = (enabled: boolean) => ipc.setLaunchOnStartup(enabled)
  const setThemeMode = (mode: ThemeMode) => ipc.setThemeMode(mode)
  const openSettings = () => ipc.openSettings()
  const exitApp = () => ipc.exitApp()

  const setActiveSpace = (spaceId: string) => ipc.setActiveSpace(spaceId)
  const addCard = (
    spaceId: string,
    pluginId: string,
    title: string,
    config?: Record<string, unknown>,
  ) => ipc.addCard(spaceId, pluginId, title, config)
  const updateCard = (
    cardId: string,
    patch: {
      title?: string
      viewMode?: 'grid' | 'list'
      collapsed?: boolean
      config?: Record<string, unknown>
    },
  ) => ipc.updateCard(cardId, patch)
  const moveCard = (cardId: string, direction: 'up' | 'down') =>
    ipc.moveCard(cardId, direction)
  const deleteCard = (cardId: string) => ipc.deleteCard(cardId)

  const restoreBackup = async (backupId: string) => {
    const snap = await ipc.restoreBackup(backupId)
    applySnapshot(snap)
    return snap
  }
  const dismissRecovery = () => ipc.dismissRecovery()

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
    setExcludedProcesses,
    setGlobalShortcut,
    setLaunchOnStartup,
    setThemeMode,
    openSettings,
    exitApp,
    setActiveSpace,
    addCard,
    updateCard,
    moveCard,
    deleteCard,
    restoreBackup,
    dismissRecovery,
  }
})
