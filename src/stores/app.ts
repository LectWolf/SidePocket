import { defineStore } from 'pinia'
import { ref } from 'vue'
import { ipc } from '@/services/ipc'
import type {
  AppStateSnapshot,
  CardInstance,
  DockSide,
  FileOpenMode,
  NotificationMode,
  NotificationPosition,
  SpaceTab,
  ThemeMode,
  VisibilityPolicy,
} from '@/types/app'

const DEFAULT_SNAPSHOT: AppStateSnapshot = {
  dockSide: 'right',
  dockMonitor: null,
  monitors: [],
  handleYRatio: 0.48,
  drawerWidth: 352,
  drawerOpen: false,
  drawerPinned: false,
  launcherOpen: false,
  hoverToOpen: true,
  themeMode: 'system',
  effectiveTheme: 'dark',
  visibilityPolicy: 'non-fullscreen',
  excludedProcesses: [],
  globalShortcut: 'Shift+Space',
  shortcutError: null,
  launchOnStartup: false,
  defaultCopyOnDrop: false,
  fileOpenMode: 'double',
  vaultPath: '',
  dataDir: '',
  updateChannel: 'stable',
  updateCdnUrl: '',
  appVersion: '0.1.1',
  buildChannel: 'stable',
  gitSha: 'dev',
  disabledPlugins: [],
  handleSuppressed: false,
  notificationMode: 'custom',
  notificationMonitor: null,
  notificationPosition: 'bottom-right',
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

  const openDrawer = (fromPointer = false) => ipc.openDrawer(fromPointer)
  const closeDrawer = () => ipc.closeDrawer()
  const toggleDrawer = () => ipc.toggleDrawer()
  const openLauncher = () => ipc.openLauncher()
  const closeLauncher = () => ipc.closeLauncher()
  const toggleLauncher = () => ipc.toggleLauncher()
  const setDrawerPinned = (pinned: boolean) => ipc.setDrawerPinned(pinned)
  const setDrawerInteractionLocked = (locked: boolean) =>
    ipc.setDrawerInteractionLocked(locked)
  const setDockSide = (side: DockSide) => ipc.setDockSide(side)
  const setDockMonitor = (monitorName: string | null) => ipc.setDockMonitor(monitorName)
  const setDrawerWidth = (width: number) => ipc.setDrawerWidth(width)
  const setHoverToOpen = (enabled: boolean) => ipc.setHoverToOpen(enabled)
  const setVisibilityPolicy = (policy: VisibilityPolicy) => ipc.setVisibilityPolicy(policy)
  const setExcludedProcesses = (processes: string[]) => ipc.setExcludedProcesses(processes)
  const setGlobalShortcut = (shortcut: string) => ipc.setGlobalShortcut(shortcut)
  const setLaunchOnStartup = (enabled: boolean) => ipc.setLaunchOnStartup(enabled)
  const setFileOpenMode = (mode: FileOpenMode) => ipc.setFileOpenMode(mode)
  const setDefaultCopyOnDrop = (enabled: boolean) => ipc.setDefaultCopyOnDrop(enabled)
  const setThemeMode = (mode: ThemeMode) => ipc.setThemeMode(mode)
  const setNotificationMode = (mode: NotificationMode) => ipc.setNotificationMode(mode)
  const setNotificationMonitor = (monitor: string | null) => ipc.setNotificationMonitor(monitor)
  const setNotificationPosition = (position: NotificationPosition) =>
    ipc.setNotificationPosition(position)
  const openSettings = () => ipc.openSettings()
  const exitApp = () => ipc.exitApp()
  const showDesktop = (monitorName?: string | null) => ipc.showDesktop(monitorName)

  const setActiveSpace = (spaceId: string) => ipc.setActiveSpace(spaceId)
  const addSpace = (name: string) => ipc.addSpace(name)
  const renameSpace = (spaceId: string, name: string) => ipc.renameSpace(spaceId, name)
  const reorderSpaces = (orderedSpaceIds: string[]) => ipc.reorderSpaces(orderedSpaceIds)
  const deleteSpace = (spaceId: string) => ipc.deleteSpace(spaceId)
  const restoreSpace = (space: SpaceTab, index: number | undefined, cards: CardInstance[]) =>
    ipc.restoreSpace(space, index, cards)
  const addCard = (
    spaceId: string,
    pluginId: string,
    title: string,
    config?: Record<string, unknown>,
  ) => ipc.addCard(spaceId, pluginId, title, config)
  const updateCard = (
    cardId: string,
    patch: {
      spaceId?: string
      title?: string
      viewMode?: 'grid' | 'list'
      collapsed?: boolean
      config?: Record<string, unknown>
    },
  ) => ipc.updateCard(cardId, patch)
  const reorderCards = (spaceId: string, orderedCardIds: string[]) =>
    ipc.reorderCards(spaceId, orderedCardIds)
  const deleteCard = (cardId: string) => ipc.deleteCard(cardId)
  const restoreCard = (card: CardInstance, index?: number) =>
    ipc.restoreCard(card, index)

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
    openLauncher,
    closeLauncher,
    toggleLauncher,
    setDrawerPinned,
    setDrawerInteractionLocked,
    setDockSide,
    setDockMonitor,
    setDrawerWidth,
    setHoverToOpen,
    setVisibilityPolicy,
    setExcludedProcesses,
    setGlobalShortcut,
    setLaunchOnStartup,
    setFileOpenMode,
    setDefaultCopyOnDrop,
    setThemeMode,
    setNotificationMode,
    setNotificationMonitor,
    setNotificationPosition,
    openSettings,
    exitApp,
    showDesktop,
    setActiveSpace,
    addSpace,
    renameSpace,
    reorderSpaces,
    deleteSpace,
    restoreSpace,
    addCard,
    updateCard,
    reorderCards,
    deleteCard,
    restoreCard,
    restoreBackup,
    dismissRecovery,
  }
})
