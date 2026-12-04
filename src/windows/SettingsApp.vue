<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  AlertTriangle,
  AppWindow,
  Archive,
  Bell,
  Check,
  Crosshair,
  Database,
  Download,
  ExternalLink,
  Eye,
  FileArchive,
  Folder,
  FolderCog,
  FolderOpen,
  Palette,
  Plus,
  Power,
  Puzzle,
  RefreshCw,
  RotateCcw,
  Search,
  ShieldCheck,
  Sliders,
  Trash2,
  Upload,
  X,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpButton from '@/components/ui/SpButton.vue'
import SpContextMenu from '@/components/ui/SpContextMenu.vue'
import SpHotkeyRecorder from '@/components/ui/SpHotkeyRecorder.vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpInput from '@/components/ui/SpInput.vue'
import SpModal from '@/components/ui/SpModal.vue'
import SpRecoveryModal from '@/components/ui/SpRecoveryModal.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import SpSegmented from '@/components/ui/SpSegmented.vue'
import SpSelect, { type SelectOption } from '@/components/ui/SpSelect.vue'
import SpSwitch from '@/components/ui/SpSwitch.vue'
import SpToastHost from '@/components/ui/SpToastHost.vue'
import SpWindowBar from '@/components/ui/SpWindowBar.vue'
import { useToast } from '@/composables/useToast'
import { describePluginPermission } from '@/plugins/permissions'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import { formatBackupReason } from '@/utils/backup'
import type {
  BackupSummary,
  BuiltinPluginBrief,
  ContextMenuItem,
  DockSide,
  FileOpenMode,
  InstalledPluginInfo,
  NotificationMode,
  NotificationPosition,
  PluginImportPreview,
  RunningWindowInfo,
  ThemeMode,
  UpdateChannel,
  UpdateCheckResult,
  UpdateProgressEvent,
  VisibilityPolicy,
} from '@/types/app'

type SectionId = 'general' | 'appearance' | 'display' | 'storage' | 'plugins'

const store = useAppStore()
const toast = useToast()

const activeSection = ref<SectionId>('general')
const exitConfirmVisible = ref(false)
const processInput = ref('')
const windowPickerVisible = ref(false)
const windowSearch = ref('')
const runningWindows = ref<RunningWindowInfo[]>([])
const capturingWindow = ref(false)
const backups = ref<BackupSummary[]>([])
const backupBusy = ref(false)
const restoreTarget = ref<BackupSummary | null>(null)
const installedPlugins = ref<InstalledPluginInfo[]>([])
const missingBuiltins = ref<BuiltinPluginBrief[]>([])
const pluginsBusy = ref(false)
const armedUninstallId = ref<string | null>(null)
const importPreview = ref<PluginImportPreview | null>(null)
const importMenu = ref<{ visible: boolean; x: number; y: number }>({
  visible: false,
  x: 0,
  y: 0,
})
const pluginCardMenu = ref<{
  visible: boolean
  x: number
  y: number
  plugin: InstalledPluginInfo | null
}>({
  visible: false,
  x: 0,
  y: 0,
  plugin: null,
})
const vaultMigrating = ref(false)
const dataMigrating = ref(false)
const checkingUpdate = ref(false)
const updatingNow = ref(false)
const updateResult = ref<UpdateCheckResult | null>(null)
const updateError = ref('')
const updateProgress = ref<UpdateProgressEvent | null>(null)
const showCdnConfig = ref(false)
const customCdnDraft = ref('')
let armUninstallTimer: number | undefined
let unlistenPlugins: (() => void) | null = null
let unlistenUpdater: (() => void) | null = null

const navItems: { id: SectionId; label: string; icon: unknown }[] = [
  { id: 'general', label: '常规', icon: Sliders },
  { id: 'appearance', label: '外观', icon: Palette },
  { id: 'display', label: '停靠与避让', icon: Eye },
  { id: 'storage', label: '文件与备份', icon: Database },
  { id: 'plugins', label: '扩展卡片', icon: Puzzle },
]

const themeOptions: { value: ThemeMode; label: string }[] = [
  { value: 'system', label: '跟随系统' },
  { value: 'dark', label: '深色' },
  { value: 'light', label: '浅色' },
]

const widthOptions = [
  { value: 320, label: '紧凑' },
  { value: 352, label: '标准' },
  { value: 392, label: '宽敞' },
]

const dockOptions: { value: DockSide; label: string }[] = [
  { value: 'left', label: '屏幕左侧' },
  { value: 'right', label: '屏幕右侧' },
]

const dropModeOptions = [
  { value: 'move', label: '默认移入' },
  { value: 'copy', label: '默认复制' },
]

const fileOpenModeOptions: { value: FileOpenMode; label: string }[] = [
  { value: 'double', label: '双击打开' },
  { value: 'single', label: '单击打开' },
]

const updateChannelOptions: { value: UpdateChannel; label: string }[] = [
  { value: 'stable', label: '稳定版' },
  { value: 'preview', label: '预览版' },
]

const notificationModeOptions: { value: NotificationMode; label: string }[] = [
  { value: 'custom', label: '自绘浮窗' },
  { value: 'windows', label: 'Windows 原生' },
]

const notificationPosOptions: { value: NotificationPosition; label: string }[] = [
  { value: 'bottom-right', label: '右下角' },
  { value: 'top-right', label: '右上角' },
  { value: 'bottom-left', label: '左下角' },
  { value: 'top-left', label: '左上角' },
]

const selectedNotifyMonitorValue = computed(
  () => store.state.notificationMonitor ?? '__primary__',
)

const importMenuItems: ContextMenuItem[] = [
  { id: 'import-zip', label: '从 ZIP 压缩包导入', icon: FileArchive },
  { id: 'import-dir', label: '从文件夹导入', icon: Folder },
]

const pluginCardMenuItems = computed<ContextMenuItem[]>(() => {
  const plugin = pluginCardMenu.value.plugin
  if (!plugin) return []
  return [
    {
      id: 'export-zip',
      label: '导出为 ZIP 插件包',
      icon: Download,
      disabled: Boolean(plugin.error),
    },
    { id: 'open-dir', label: '打开扩展目录', icon: FolderOpen },
    { id: 'div-plugin', label: '', divider: true },
    {
      id: 'toggle',
      label: plugin.enabled ? '停用扩展' : '启用扩展',
      icon: Power,
      disabled: Boolean(plugin.error),
    },
    {
      id: 'uninstall',
      label: '卸载扩展',
      confirmLabel: '再次点击确认卸载',
      icon: Trash2,
      danger: true,
    },
  ]
})

const monitorOptions = computed<SelectOption[]>(() => {
  const list: SelectOption[] = [
    {
      value: '__primary__',
      label: '跟随主屏幕',
      description: '自动停靠在系统主显示器上',
    },
  ]
  for (const m of store.state.monitors) {
    list.push({
      value: m.name,
      label: m.label,
      description: `${m.width} × ${m.height}`,
    })
  }
  return list
})

const selectedMonitorValue = computed(() => store.state.dockMonitor ?? '__primary__')

const visibilityOptions: SelectOption<VisibilityPolicy>[] = [
  {
    value: 'non-fullscreen',
    label: '智能隐藏（默认）',
    description: '全屏看视频或玩游戏时自动隐藏，避免遮挡画面',
  },
  {
    value: 'desktop-only',
    label: '仅在桌面显示',
    description: '只有回到桌面时才显示边缘胶囊',
  },
  {
    value: 'hidden',
    label: '始终隐藏胶囊',
    description: '不在屏幕边缘显示，仅通过快捷键使用搜索',
  },
]

const currentSectionTitle = computed(
  () => navItems.find((n) => n.id === activeSection.value)?.label ?? '',
)

function formatBackupTime(ms: number) {
  return new Date(ms).toLocaleString('zh-CN', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}

async function refreshBackups() {
  backups.value = await ipc.listBackups()
}

async function onStartupToggle(val: boolean) {
  try {
    await store.setLaunchOnStartup(val)
    toast.show(val ? '已开启 Windows 开机自启' : '已关闭开机自启', 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function onFileOpenModeChange(mode: FileOpenMode) {
  try {
    await store.setFileOpenMode(mode)
    toast.show(mode === 'double' ? '已切换为双击打开文件' : '已切换为单击打开文件', 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function onShortcutChange(shortcut: string) {
  try {
    await store.setGlobalShortcut(shortcut)
    toast.show(`快捷搜索热键已更新为 ${shortcut}`, 'success')
  } catch (err) {
    toast.show(String(err), 'danger', 4200)
  }
}

function onMonitorChange(value: string) {
  const next = value === '__primary__' ? null : value
  void store.setDockMonitor(next)
  toast.show('停靠显示器已切换')
}

async function onNotificationModeChange(mode: NotificationMode) {
  try {
    await store.setNotificationMode(mode)
    toast.show(
      mode === 'custom'
        ? '已切换为默认自绘悬浮通知'
        : '已降级为 Windows 原生系统通知',
    )
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function onNotificationMonitorChange(value: string) {
  const next = value === '__primary__' ? null : value
  try {
    await store.setNotificationMonitor(next)
    toast.show('提示显示屏幕已更新')
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function onNotificationPositionChange(pos: NotificationPosition) {
  try {
    await store.setNotificationPosition(pos)
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleSendTestNotification() {
  try {
    await ipc.sendTestNotification()
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

function onVisibilityChange(policy: VisibilityPolicy) {
  void store.setVisibilityPolicy(policy)
  toast.show('显示避让策略已实时生效')
}

async function addExcludedProcess() {
  const raw = processInput.value.trim().toLowerCase()
  if (!raw) return
  const normalized = raw.endsWith('.exe') ? raw : `${raw}.exe`
  if (store.state.excludedProcesses.includes(normalized)) {
    toast.show(`${normalized} 已在黑名单中`)
    return
  }
  await store.setExcludedProcesses([...store.state.excludedProcesses, normalized])
  processInput.value = ''
  toast.show(`已添加避让进程 ${normalized}`)
}

async function removeExcludedProcess(proc: string) {
  await store.setExcludedProcesses(
    store.state.excludedProcesses.filter((p) => p !== proc),
  )
}

const filteredRunningWindows = computed(() => {
  const q = windowSearch.value.trim().toLowerCase()
  if (!q) return runningWindows.value
  return runningWindows.value.filter(
    (w) =>
      w.windowTitle.toLowerCase().includes(q) ||
      w.processName.toLowerCase().includes(q),
  )
})

async function refreshRunningWindows() {
  runningWindows.value = await ipc.listRunningWindows()
}

async function openWindowPicker() {
  windowSearch.value = ''
  await refreshRunningWindows()
  windowPickerVisible.value = true
}

async function toggleWindowInBlacklist(win: RunningWindowInfo) {
  const exists = store.state.excludedProcesses.includes(win.processName)
  if (exists) {
    await removeExcludedProcess(win.processName)
    toast.show(`已从黑名单移除 ${win.processName}`)
  } else {
    await store.setExcludedProcesses([...store.state.excludedProcesses, win.processName])
    toast.show(`已添加避让进程 ${win.processName}`, 'success')
  }
}

async function handleCaptureWindow() {
  if (capturingWindow.value) return
  capturingWindow.value = true
  try {
    const captured = await ipc.captureWindowProcess()
    if (!captured) {
      toast.show('已取消窗口捕获')
      return
    }
    if (!store.state.excludedProcesses.includes(captured.processName)) {
      await store.setExcludedProcesses([
        ...store.state.excludedProcesses,
        captured.processName,
      ])
      toast.show(
        `已捕获并添加：${captured.windowTitle} (${captured.processName})`,
        'success',
        3200,
      )
    } else {
      toast.show(`${captured.processName} 已在黑名单中`)
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    capturingWindow.value = false
  }
}

async function handleCreateBackup() {
  backupBusy.value = true
  try {
    await ipc.createBackup()
    await refreshBackups()
    toast.show('备份已创建', 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    backupBusy.value = false
  }
}

async function confirmRestoreBackup(backupId: string) {
  backupBusy.value = true
  try {
    await store.restoreBackup(backupId)
    restoreTarget.value = null
    await refreshBackups()
    toast.show('已恢复历史备份', 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    backupBusy.value = false
  }
}

async function handleDismissRecovery() {
  backupBusy.value = true
  try {
    await store.dismissRecovery()
    await refreshBackups()
    toast.show('已恢复默认配置')
  } finally {
    backupBusy.value = false
  }
}

async function handleExportBackup() {
  try {
    const savedPath = await ipc.exportBackupDialog()
    if (savedPath) {
      toast.show('备份已导出', 'success')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleImportBackup() {
  try {
    const snap = await ipc.importBackupDialog()
    if (snap) {
      await refreshBackups()
      toast.show('已导入备份并生效', 'success')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleChangeVaultPath() {
  vaultMigrating.value = true
  try {
    const path = await ipc.setVaultPathDialog()
    if (path) {
      toast.show('收纳文件夹已迁移至新位置', 'success')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    vaultMigrating.value = false
  }
}

async function handleOpenVaultDir() {
  if (!store.state.vaultPath) return
  try {
    await ipc.openFileEntry(store.state.vaultPath, false, false)
  } catch {
    toast.show('目录尚未创建，拖入任意文件后将自动生成')
  }
}

async function handleOpenDataDir() {
  if (!store.state.dataDir) return
  try {
    await ipc.openFileEntry(store.state.dataDir, false, false)
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleMigrateDataDir() {
  dataMigrating.value = true
  try {
    const path = await ipc.migrateDataDirDialog()
    if (path) {
      await Promise.all([refreshBackups(), refreshInstalledPlugins()])
      toast.show('配置与扩展数据目录已迁移并生效', 'success')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    dataMigrating.value = false
  }
}

async function handleUpdateChannelChange(channel: UpdateChannel) {
  try {
    await ipc.setUpdateChannel(channel)
    updateResult.value = null
    updateError.value = ''
    toast.show(channel === 'preview' ? '已切换至预览版通道' : '已切换至稳定版通道')
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleSaveCdnUrl() {
  try {
    await ipc.setUpdateCdnUrl(customCdnDraft.value.trim())
    toast.show('自定义更新源已保存', 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleCheckForUpdates() {
  checkingUpdate.value = true
  updateError.value = ''
  try {
    const res = await ipc.checkForUpdates(customCdnDraft.value.trim())
    updateResult.value = res
    if (!res.hasUpdate) {
      toast.show('当前已是最新版本', 'success')
    }
  } catch (err) {
    updateError.value = String(err)
    toast.show('检查更新失败', 'danger')
  } finally {
    checkingUpdate.value = false
  }
}

async function handleDownloadAndInstall() {
  const res = updateResult.value
  if (!res || !res.installerUrl) {
    if (res?.releaseUrl) {
      await ipc.openExternalUrl(res.releaseUrl)
    }
    return
  }
  updatingNow.value = true
  updateError.value = ''
  updateProgress.value = {
    stage: 'downloading',
    percent: 1,
    downloadedBytes: 0,
    totalBytes: res.installerSize,
    sourceLabel: '准备下载...',
  }
  try {
    await ipc.downloadAndInstallUpdate({
      installerUrl: res.installerUrl,
      mirrors: res.installerMirrors,
      fileName: res.installerName,
      expectedSha256: res.installerSha256,
      expectedSize: res.installerSize,
    })
  } catch (err) {
    updatingNow.value = false
    updateProgress.value = null
    updateError.value = String(err)
    toast.show(String(err), 'danger')
  }
}

function formatBytes(bytes: number): string {
  if (bytes <= 0) return '0 MB'
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

async function refreshInstalledPlugins() {
  try {
    const [installed, missing] = await Promise.all([
      ipc.listInstalledPlugins(),
      ipc.listMissingBuiltinPlugins(),
    ])
    installedPlugins.value = installed
    missingBuiltins.value = missing
  } catch {
    // ignore
  }
}

async function handleRestoreBuiltinPlugins(pluginId?: string) {
  pluginsBusy.value = true
  try {
    const restored = await ipc.restoreBuiltinPlugins(pluginId)
    await refreshInstalledPlugins()
    if (restored.length > 0) {
      toast.show(
        pluginId ? '已恢复该内置插件' : `已恢复 ${restored.length} 个内置插件`,
        'success',
      )
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    pluginsBusy.value = false
  }
}

async function handleTogglePlugin(pluginId: string, enabled: boolean) {
  try {
    await ipc.setPluginEnabled(pluginId, enabled)
    await refreshInstalledPlugins()
    toast.show(enabled ? '已启用插件' : '已停用插件')
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

function openImportMenu(e: MouseEvent) {
  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect()
  importMenu.value = {
    visible: true,
    x: rect.left,
    y: rect.bottom + 6,
  }
}

async function onImportMenuSelect(actionId: string) {
  if (actionId === 'import-zip') {
    await handleImportPluginZip()
  } else if (actionId === 'import-dir') {
    await handleImportPlugin()
  }
}

async function handleImportPlugin() {
  pluginsBusy.value = true
  try {
    const preview = await ipc.inspectPluginDialog()
    if (preview) {
      importPreview.value = preview
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    pluginsBusy.value = false
  }
}

async function handleImportPluginZip() {
  pluginsBusy.value = true
  try {
    const preview = await ipc.inspectPluginZipDialog()
    if (preview) {
      importPreview.value = preview
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    pluginsBusy.value = false
  }
}

function closeImportPreview() {
  const cleanupDir = importPreview.value?.cleanupDir
  importPreview.value = null
  if (cleanupDir) {
    void ipc.cancelImportPluginStaging(cleanupDir)
  }
}

async function confirmImportPreview() {
  const preview = importPreview.value
  if (!preview) return
  pluginsBusy.value = true
  try {
    const info = await ipc.confirmImportPlugin(preview.sourceDir, preview.cleanupDir)
    importPreview.value = null
    await refreshInstalledPlugins()
    toast.show(`已导入扩展「${info.manifest.name}」v${info.manifest.version}`, 'success')
  } catch (err) {
    importPreview.value = null
    toast.show(String(err), 'danger')
  } finally {
    pluginsBusy.value = false
  }
}

function openPluginCardMenu(e: MouseEvent, plugin: InstalledPluginInfo) {
  e.preventDefault()
  pluginCardMenu.value = {
    visible: true,
    x: e.clientX,
    y: e.clientY,
    plugin,
  }
}

async function handleExportPluginZip(pluginId: string) {
  try {
    const saved = await ipc.exportPluginZipDialog(pluginId)
    if (saved) {
      toast.show('已导出为 ZIP 插件包', 'success')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function onPluginCardMenuSelect(actionId: string) {
  const plugin = pluginCardMenu.value.plugin
  if (!plugin) return
  if (actionId === 'export-zip') {
    await handleExportPluginZip(plugin.manifest.id)
  } else if (actionId === 'open-dir') {
    try {
      await ipc.openFileEntry(plugin.dirPath, false, false)
    } catch (err) {
      toast.show(String(err), 'danger')
    }
  } else if (actionId === 'toggle') {
    await handleTogglePlugin(plugin.manifest.id, !plugin.enabled)
  } else if (actionId === 'uninstall') {
    armedUninstallId.value = plugin.manifest.id
    await handleUninstallPlugin(plugin)
  }
}

function hasElevatedOrHighRisk(perms: string[]): boolean {
  return perms.some((p) => {
    const r = describePluginPermission(p).risk
    return r === 'high' || r === 'elevated'
  })
}

function permBadgeClass(perm: string): string {
  const risk = describePluginPermission(perm).risk
  if (risk === 'high') {
    return 'bg-[var(--sp-danger-soft)] text-[var(--sp-danger)] border-[var(--sp-danger)]/25'
  }
  if (risk === 'elevated') {
    return 'bg-amber-500/12 text-amber-600 dark:text-amber-300 border-amber-500/25'
  }
  return 'bg-[var(--sp-surface-elevated)] text-[var(--sp-text-secondary)] border-[var(--sp-card-border)]'
}

async function handleOpenPluginsDir() {
  try {
    await ipc.openPluginsDir()
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleUninstallPlugin(plugin: InstalledPluginInfo) {
  const id = plugin.manifest.id
  if (armedUninstallId.value !== id) {
    armedUninstallId.value = id
    window.clearTimeout(armUninstallTimer)
    armUninstallTimer = window.setTimeout(() => {
      armedUninstallId.value = null
    }, 3000)
    return
  }
  window.clearTimeout(armUninstallTimer)
  armedUninstallId.value = null
  try {
    await ipc.uninstallPlugin(id)
    await refreshInstalledPlugins()
    if (plugin.isSample) {
      toast.show(`已卸载内置插件「${plugin.manifest.name}」`, 'danger', 6000, {
        label: '撤回',
        onClick: async () => {
          await handleRestoreBuiltinPlugins(id)
        },
      })
    } else {
      toast.show(`已卸载插件「${plugin.manifest.name}」`, 'danger')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

watch(activeSection, (sec) => {
  if (sec === 'storage') {
    void refreshBackups()
  } else if (sec === 'plugins') {
    void refreshInstalledPlugins()
  }
})

onMounted(async () => {
  await store.init()
  customCdnDraft.value = store.state.updateCdnUrl ?? ''
  await Promise.all([refreshBackups(), refreshInstalledPlugins()])
  unlistenPlugins = await ipc.onPluginsChanged(() => {
    void refreshInstalledPlugins()
  })
  unlistenUpdater = await ipc.onUpdaterProgress((ev) => {
    updateProgress.value = ev
  })
})

onBeforeUnmount(() => {
  window.clearTimeout(armUninstallTimer)
  unlistenPlugins?.()
  unlistenUpdater?.()
  store.dispose()
})
</script>

<template>
  <!-- 贴合 Windows 11 原生 DWM 圆角与 Acrylic，无多余外边框与内边距避免双圈轮廓 -->
  <div class="flex h-full w-full flex-col overflow-hidden bg-[var(--sp-drawer-bg)]">
    <SpWindowBar title="设置">
      <template #icon>
        <SidePocketMark :size="18" />
      </template>
    </SpWindowBar>

    <div class="flex min-h-0 flex-1">
      <!-- 左侧导航栏 -->
      <nav class="flex w-[196px] shrink-0 flex-col justify-between border-r border-[var(--sp-card-border)] p-3">
        <div class="space-y-1">
          <button
            v-for="item in navItems"
            :key="item.id"
            type="button"
            class="flex w-full items-center gap-2.5 rounded-[var(--sp-radius-control)] px-3 py-2 text-left text-[13px] font-medium transition-all cursor-pointer"
            :class="
              activeSection === item.id
                ? 'bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)]'
                : 'text-[var(--sp-text-secondary)] hover:bg-[var(--sp-surface-subtle)] hover:text-[var(--sp-text-primary)]'
            "
            @click="activeSection = item.id"
          >
            <component :is="item.icon" class="h-4 w-4 shrink-0" />
            <span>{{ item.label }}</span>
          </button>
        </div>

        <div class="border-t border-[var(--sp-card-border)] pt-3">
          <SpButton
            variant="danger"
            class="w-full justify-start"
            @click="exitConfirmVisible = true"
          >
            <Power class="h-3.5 w-3.5" />
            <span>退出 SidePocket</span>
          </SpButton>
        </div>
      </nav>

      <!-- 右侧内容区 -->
      <SpScrollArea>
        <main class="space-y-4 p-6">
          <div>
            <h1 class="text-base font-semibold text-[var(--sp-text-primary)]">
              {{ currentSectionTitle }}
            </h1>
          </div>

          <!-- 常规 -->
          <template v-if="activeSection === 'general'">
            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    开机自动启动
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    登录系统后自动在屏幕边缘待命
                  </div>
                </div>
                <SpSwitch
                  :model-value="store.state.launchOnStartup"
                  @update:model-value="onStartupToggle"
                />
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    文件打开方式
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    选择单击或双击打开文件与文件夹
                  </div>
                </div>
                <SpSegmented
                  :model-value="store.state.fileOpenMode"
                  :options="fileOpenModeOptions"
                  @update:model-value="onFileOpenModeChange($event as FileOpenMode)"
                />
              </div>

              <div class="space-y-2.5 p-4">
                <div class="flex items-center justify-between gap-4">
                  <div>
                    <div class="flex items-center gap-2 text-[13px] font-medium text-[var(--sp-text-primary)]">
                      <span>快捷搜索快捷键</span>
                      <span
                        v-if="!store.state.shortcutError"
                        class="rounded-full bg-[var(--sp-success-soft)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--sp-success)]"
                      >
                        已启用
                      </span>
                      <span
                        v-else
                        class="rounded-full bg-[var(--sp-danger-soft)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--sp-danger)]"
                      >
                        按键冲突
                      </span>
                    </div>
                    <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                      随时在屏幕中央唤出快捷搜索（默认 Shift+Space，冲突时可重新录制）
                    </div>
                  </div>
                  <div class="flex shrink-0 items-center gap-2">
                    <SpButton
                      v-if="store.state.globalShortcut !== 'Shift+Space'"
                      size="sm"
                      variant="ghost"
                      @click="onShortcutChange('Shift+Space')"
                    >
                      恢复默认
                    </SpButton>
                    <SpHotkeyRecorder
                      :model-value="store.state.globalShortcut"
                      @update:model-value="onShortcutChange"
                    />
                  </div>
                </div>
                <div
                  v-if="store.state.shortcutError"
                  class="rounded-[var(--sp-radius-control)] bg-[var(--sp-danger-soft)] px-3 py-2 text-xs text-[var(--sp-danger)]"
                >
                  {{ store.state.shortcutError }}
                </div>
              </div>
            </div>

            <!-- 系统级通知 -->
            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="flex items-center gap-2 text-[13px] font-medium text-[var(--sp-text-primary)]">
                    <Bell class="h-4 w-4 text-[var(--sp-accent)]" />
                    <span>系统级提示</span>
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    默认使用不抢焦点的自绘浮窗，支持任意富内容与交互操作
                  </div>
                </div>
                <SpButton size="sm" variant="secondary" @click="handleSendTestNotification">
                  发送测试提示
                </SpButton>
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    提示展示方式
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    可切换为系统原生 Toast 提示（富内容与按钮将自动简化展示）
                  </div>
                </div>
                <SpSegmented
                  :model-value="store.state.notificationMode"
                  :options="notificationModeOptions"
                  @update:model-value="onNotificationModeChange($event as NotificationMode)"
                />
              </div>

              <template v-if="store.state.notificationMode === 'custom'">
                <div class="flex items-center justify-between gap-4 p-4">
                  <div>
                    <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                      提示显示屏幕
                    </div>
                    <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                      指定自绘系统提示浮窗弹出在哪一块物理显示器
                    </div>
                  </div>
                  <SpSelect
                    :model-value="selectedNotifyMonitorValue"
                    :options="monitorOptions"
                    @update:model-value="onNotificationMonitorChange"
                  />
                </div>

                <div class="flex items-center justify-between gap-4 p-4">
                  <div>
                    <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                      浮窗弹出位置
                    </div>
                    <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                      多条提示将自动按屏幕边缘方向错峰堆叠
                    </div>
                  </div>
                  <SpSegmented
                    :model-value="store.state.notificationPosition"
                    :options="notificationPosOptions"
                    @update:model-value="onNotificationPositionChange($event as NotificationPosition)"
                  />
                </div>
              </template>
            </div>

            <!-- 版本与更新 -->
            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="flex items-center gap-2 text-[13px] font-medium text-[var(--sp-text-primary)]">
                    <span>版本与更新</span>
                    <span class="rounded-full bg-[var(--sp-surface-subtle)] px-2 py-0.5 text-[11px] font-medium text-[var(--sp-text-secondary)]">
                      v{{ store.state.appVersion }}
                    </span>
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    默认跟随稳定版；开启预览版可抢先体验开发中的新功能
                  </div>
                </div>
                <SpSegmented
                  :model-value="store.state.updateChannel"
                  :options="updateChannelOptions"
                  @update:model-value="handleUpdateChannelChange($event as UpdateChannel)"
                />
              </div>

              <div class="space-y-3 p-4">
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <div class="text-xs text-[var(--sp-text-secondary)]">
                    <template v-if="updateResult">
                      <span v-if="updateResult.hasUpdate" class="font-medium text-[var(--sp-accent)]">
                        发现新版本 v{{ updateResult.latestVersion }}（{{ updateResult.isPrerelease ? '预览版' : '稳定版' }} · {{ updateResult.sourceName }}）
                      </span>
                      <span v-else class="text-[var(--sp-success)]">
                        当前已是最新{{ store.state.updateChannel === 'preview' ? '预览版' : '稳定版' }} · 来源 {{ updateResult.sourceName }}
                      </span>
                    </template>
                    <template v-else>
                      通过 CDN 加速检查更新并支持校验后自动覆盖升级
                    </template>
                  </div>

                  <div class="flex items-center gap-2">
                    <SpButton
                      size="sm"
                      variant="ghost"
                      @click="showCdnConfig = !showCdnConfig"
                    >
                      <span>{{ showCdnConfig ? '收起源设置' : '自定义源' }}</span>
                    </SpButton>
                    <SpButton
                      size="sm"
                      variant="secondary"
                      :disabled="checkingUpdate || updatingNow"
                      @click="handleCheckForUpdates"
                    >
                      <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': checkingUpdate }" />
                      <span>{{ checkingUpdate ? '检查中...' : '检查更新' }}</span>
                    </SpButton>
                  </div>
                </div>

                <div v-if="showCdnConfig" class="flex items-center gap-2 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-2.5">
                  <SpInput
                    v-model="customCdnDraft"
                    placeholder="留空默认优先 jsDelivr CDN（可填写自定义 update.json 地址）"
                  />
                  <SpButton size="sm" variant="secondary" @click="handleSaveCdnUrl">
                    保存
                  </SpButton>
                </div>

                <div
                  v-if="updateError"
                  class="rounded-[var(--sp-radius-control)] bg-[var(--sp-danger-soft)] px-3 py-2 text-xs text-[var(--sp-danger)]"
                >
                  {{ updateError }}
                </div>

                <div
                  v-if="updateProgress"
                  class="space-y-1.5 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-3"
                >
                  <div class="flex items-center justify-between text-xs">
                    <span class="font-medium text-[var(--sp-text-primary)]">
                      {{
                        updateProgress.stage === 'verifying'
                          ? '正在校验安装包完整性...'
                          : updateProgress.stage === 'installing'
                            ? '校验通过，正在自动重启完成升级...'
                            : `正在通过 ${updateProgress.sourceLabel} 下载更新...`
                      }}
                    </span>
                    <span class="tabular-nums text-[var(--sp-text-secondary)]">
                      {{ updateProgress.percent }}%
                      <template v-if="updateProgress.totalBytes > 0">
                        · {{ formatBytes(updateProgress.downloadedBytes) }} / {{ formatBytes(updateProgress.totalBytes) }}
                      </template>
                    </span>
                  </div>
                  <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--sp-card-border)]">
                    <div
                      class="h-full rounded-full bg-[var(--sp-accent)] transition-all duration-150"
                      :style="{ width: `${updateProgress.percent}%` }"
                    />
                  </div>
                </div>

                <div
                  v-if="updateResult && updateResult.hasUpdate"
                  class="space-y-2.5 rounded-[var(--sp-radius-control)] border border-[var(--sp-accent)]/25 bg-[var(--sp-surface-subtle)] p-3"
                >
                  <div
                    v-if="updateResult.notes"
                    class="max-h-[110px] overflow-y-auto whitespace-pre-wrap text-xs leading-relaxed text-[var(--sp-text-secondary)]"
                  >
                    {{ updateResult.notes }}
                  </div>
                  <div class="flex items-center justify-end gap-2">
                    <SpButton
                      v-if="updateResult.releaseUrl"
                      size="sm"
                      variant="ghost"
                      @click="ipc.openExternalUrl(updateResult.releaseUrl)"
                    >
                      <ExternalLink class="h-3.5 w-3.5" />
                      <span>查看发布页</span>
                    </SpButton>
                    <SpButton
                      size="sm"
                      variant="primary"
                      :disabled="updatingNow"
                      @click="handleDownloadAndInstall"
                    >
                      <Download class="h-3.5 w-3.5" />
                      <span>{{ updatingNow ? '更新中...' : '立即更新并重启' }}</span>
                    </SpButton>
                  </div>
                </div>
              </div>
            </div>
          </template>

          <!-- 外观 -->
          <template v-else-if="activeSection === 'appearance'">
            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    主题外观
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    切换深色、浅色或跟随系统
                  </div>
                </div>
                <SpSegmented
                  :model-value="store.state.themeMode"
                  :options="themeOptions"
                  @update:model-value="store.setThemeMode($event)"
                />
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    侧栏宽度
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    调整展开后的侧栏显示宽度
                  </div>
                </div>
                <SpSegmented
                  :model-value="store.state.drawerWidth"
                  :options="widthOptions"
                  @update:model-value="store.setDrawerWidth($event)"
                />
              </div>
            </div>
          </template>

          <!-- 停靠与避让 -->
          <template v-else-if="activeSection === 'display'">
            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    停靠屏幕
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    选择侧栏停靠的显示器，也可直接拖住胶囊跨越屏幕
                  </div>
                </div>
                <SpSelect
                  :model-value="selectedMonitorValue"
                  :options="monitorOptions"
                  @update:model-value="onMonitorChange"
                />
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    停靠位置
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    按住胶囊底部抓手拖过屏幕中线也可切换左右
                  </div>
                </div>
                <SpSegmented
                  :model-value="store.state.dockSide"
                  :options="dockOptions"
                  @update:model-value="store.setDockSide($event)"
                />
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    悬停自动展开
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    鼠标移到胶囊图标上自动展开侧栏，移开后自动收起
                  </div>
                </div>
                <SpSwitch
                  :model-value="store.state.hoverToOpen"
                  @update:model-value="store.setHoverToOpen($event)"
                />
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    胶囊显示方式
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    全屏看视频或玩游戏时自动隐藏，避免遮挡画面
                  </div>
                </div>
                <SpSelect
                  :model-value="store.state.visibilityPolicy"
                  :options="visibilityOptions"
                  @update:model-value="onVisibilityChange"
                />
              </div>
            </div>

            <!-- 应用避让名单 -->
            <div class="sp-glass-card space-y-3 rounded-[var(--sp-radius-card)] p-4">
              <div class="flex flex-wrap items-start justify-between gap-2">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    应用避让名单
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    使用以下应用时自动隐藏胶囊（可直接点击窗口捕获或从列表勾选）
                  </div>
                </div>

                <div class="flex shrink-0 items-center gap-1.5">
                  <SpButton size="sm" variant="secondary" @click="openWindowPicker">
                    <AppWindow class="h-3.5 w-3.5" />
                    <span>选择应用</span>
                  </SpButton>
                  <SpButton
                    size="sm"
                    variant="primary"
                    :disabled="capturingWindow"
                    @click="handleCaptureWindow"
                  >
                    <Crosshair class="h-3.5 w-3.5" />
                    <span>{{ capturingWindow ? '点击目标窗口...' : '点选窗口' }}</span>
                  </SpButton>
                </div>
              </div>

              <div class="flex items-center gap-2">
                <SpInput
                  v-model="processInput"
                  placeholder="输入应用文件名（如 obs64.exe、game.exe）..."
                  @keydown.enter="addExcludedProcess"
                />
                <SpButton variant="secondary" size="sm" @click="addExcludedProcess">
                  <Plus class="h-3.5 w-3.5" />
                  <span>添加</span>
                </SpButton>
              </div>

              <div v-if="store.state.excludedProcesses.length > 0" class="flex flex-wrap gap-1.5">
                <span
                  v-for="proc in store.state.excludedProcesses"
                  :key="proc"
                  class="inline-flex items-center gap-1.5 rounded-full border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2.5 py-1 text-xs text-[var(--sp-text-primary)]"
                >
                  <span>{{ proc }}</span>
                  <button
                    type="button"
                    aria-label="移除进程"
                    class="rounded-full text-[var(--sp-text-muted)] hover:text-[var(--sp-danger)] cursor-pointer"
                    @click="removeExcludedProcess(proc)"
                  >
                    <X class="h-3 w-3" />
                  </button>
                </span>
              </div>
              <p v-else class="text-[11px] text-[var(--sp-text-muted)]">
                暂无黑名单进程
              </p>
            </div>
          </template>

          <!-- 文件与备份 -->
          <template v-else-if="activeSection === 'storage'">
            <div class="sp-glass-card flex items-center justify-between gap-4 rounded-[var(--sp-radius-card)] p-4">
              <div class="flex items-start gap-3">
                <AlertTriangle
                  v-if="store.state.recovery.hasIssues"
                  class="mt-0.5 h-4 w-4 shrink-0 text-[var(--sp-danger)]"
                />
                <ShieldCheck
                  v-else
                  class="mt-0.5 h-4 w-4 shrink-0 text-[var(--sp-success)]"
                />
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    {{
                      store.state.recovery.hasIssues
                        ? '检测到配置异常，请核对或还原备份'
                        : '数据状态正常'
                    }}
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    自动保留最近 10 份历史备份，出现意外可随时一键还原
                  </div>
                </div>
              </div>

              <SpButton
                size="sm"
                variant="primary"
                :disabled="backupBusy"
                @click="handleCreateBackup"
              >
                <Archive class="h-3.5 w-3.5" />
                <span>立即备份</span>
              </SpButton>
            </div>

            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2 text-[13px] font-medium text-[var(--sp-text-primary)]">
                    <FolderCog class="h-4 w-4 text-[var(--sp-accent)]" />
                    <span>收纳文件夹位置</span>
                  </div>
                  <div class="mt-0.5 truncate text-xs text-[var(--sp-text-muted)]" :title="store.state.vaultPath">
                    {{ store.state.vaultPath }}
                  </div>
                </div>
                <div class="flex shrink-0 items-center gap-2">
                  <SpButton size="sm" variant="secondary" @click="handleOpenVaultDir">
                    <span>打开</span>
                  </SpButton>
                  <SpButton
                    size="sm"
                    variant="secondary"
                    :disabled="vaultMigrating"
                    @click="handleChangeVaultPath"
                  >
                    <span>{{ vaultMigrating ? '迁移中...' : '迁移' }}</span>
                  </SpButton>
                </div>
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2 text-[13px] font-medium text-[var(--sp-text-primary)]">
                    <Database class="h-4 w-4 text-[var(--sp-accent)]" />
                    <span>配置与扩展数据位置</span>
                  </div>
                  <div class="mt-0.5 truncate text-xs text-[var(--sp-text-muted)]">
                    {{ store.state.dataDir }}
                  </div>
                </div>
                <div class="flex shrink-0 items-center gap-2">
                  <SpButton size="sm" variant="secondary" @click="handleOpenDataDir">
                    <span>打开</span>
                  </SpButton>
                  <SpButton
                    size="sm"
                    variant="secondary"
                    :disabled="dataMigrating"
                    @click="handleMigrateDataDir"
                  >
                    <span>{{ dataMigrating ? '迁移中...' : '迁移' }}</span>
                  </SpButton>
                </div>
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    拖入文件方式
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    拖入时按住 Ctrl 可临时复制；拖入应用会自动创建快捷方式
                  </div>
                </div>
                <SpSegmented
                  :model-value="store.state.defaultCopyOnDrop ? 'copy' : 'move'"
                  :options="dropModeOptions"
                  @update:model-value="store.setDefaultCopyOnDrop($event === 'copy')"
                />
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div class="min-w-0">
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    备份文件导入与导出
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    将当前设置与卡片布局保存为文件，方便迁移或重装后恢复
                  </div>
                </div>
                <div class="flex shrink-0 items-center gap-2">
                  <SpButton size="sm" variant="secondary" @click="handleExportBackup">
                    <Download class="h-3.5 w-3.5" />
                    <span>导出</span>
                  </SpButton>
                  <SpButton size="sm" variant="secondary" @click="handleImportBackup">
                    <Upload class="h-3.5 w-3.5" />
                    <span>导入</span>
                  </SpButton>
                </div>
              </div>
            </div>

            <div class="sp-glass-card space-y-2.5 rounded-[var(--sp-radius-card)] p-4">
              <div class="flex items-center justify-between">
                <span class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                  历史备份（{{ backups.length }} / 10）
                </span>
                <span class="text-[11px] text-[var(--sp-text-muted)]">
                  布局调整时会自动保留快照
                </span>
              </div>

              <div v-if="backups.length > 0" class="space-y-1.5">
                <div
                  v-for="b in backups"
                  :key="b.id"
                  class="flex items-center justify-between rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-3 py-2"
                >
                  <div class="min-w-0">
                    <div class="flex items-center gap-2 text-xs font-medium text-[var(--sp-text-primary)]">
                      <span>{{ formatBackupTime(b.createdAtMs) }}</span>
                      <span class="rounded bg-[var(--sp-surface-subtle-hover)] px-1.5 py-[1px] text-[10px] text-[var(--sp-text-secondary)]">
                        {{ formatBackupReason(b.reason) }}
                      </span>
                      <span
                        v-if="!b.valid"
                        class="rounded bg-[var(--sp-danger-soft)] px-1.5 py-[1px] text-[10px] text-[var(--sp-danger)]"
                      >
                        已损坏
                      </span>
                    </div>
                    <div class="mt-0.5 text-[11px] text-[var(--sp-text-muted)]">
                      含 {{ b.cardCount }} 张卡片
                    </div>
                  </div>

                  <SpButton
                    size="sm"
                    variant="ghost"
                    :disabled="!b.valid || backupBusy"
                    @click="restoreTarget = b"
                  >
                    <RotateCcw class="h-3.5 w-3.5" />
                    <span>恢复</span>
                  </SpButton>
                </div>
              </div>
              <p v-else class="text-xs text-[var(--sp-text-muted)]">
                暂无历史备份
              </p>
            </div>
          </template>

          <!-- 扩展卡片 -->
          <template v-else-if="activeSection === 'plugins'">
            <div class="sp-glass-card flex flex-wrap items-center justify-between gap-3 rounded-[var(--sp-radius-card)] p-4">
              <div>
                <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                  扩展小组件
                </div>
                <p class="mt-0.5 text-xs text-[var(--sp-text-secondary)]">
                  开启后可在侧栏右上角「整理模式 → 添加卡片」中添加到任意空间
                </p>
              </div>

              <div class="flex shrink-0 items-center gap-2">
                <SpButton
                  v-if="missingBuiltins.length > 0"
                  size="sm"
                  variant="secondary"
                  :disabled="pluginsBusy"
                  @click="handleRestoreBuiltinPlugins()"
                >
                  <RotateCcw class="h-3.5 w-3.5" />
                  <span>恢复内置 ({{ missingBuiltins.length }})</span>
                </SpButton>
                <SpButton
                  size="sm"
                  variant="secondary"
                  :disabled="pluginsBusy"
                  @click="openImportMenu($event)"
                >
                  <Upload class="h-3.5 w-3.5" />
                  <span>导入扩展</span>
                </SpButton>
                <SpButton size="sm" variant="secondary" @click="handleOpenPluginsDir">
                  <FolderOpen class="h-3.5 w-3.5" />
                  <span>打开目录</span>
                </SpButton>
                <SpIconButton label="刷新列表" @click="refreshInstalledPlugins">
                  <RefreshCw class="h-3.5 w-3.5" />
                </SpIconButton>
              </div>
            </div>

            <div class="sp-glass-card space-y-2.5 rounded-[var(--sp-radius-card)] p-4">
              <div class="flex items-center justify-between">
                <span class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                  已安装（{{ installedPlugins.length }}）
                </span>
                <span class="text-[11px] text-[var(--sp-text-muted)]">
                  支持 ZIP / 文件夹导入 · 右键扩展可导出 ZIP 包
                </span>
              </div>

              <div v-if="installedPlugins.length > 0" class="space-y-2">
                <div
                  v-for="plugin in installedPlugins"
                  :key="plugin.manifest.id"
                  class="flex items-center justify-between gap-3 rounded-[var(--sp-radius-control)] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] p-3 transition-colors hover:border-[var(--sp-accent)]/35"
                  @contextmenu.prevent="openPluginCardMenu($event, plugin)"
                >
                  <div class="min-w-0 flex-1 space-y-1">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <span class="text-xs font-semibold text-[var(--sp-text-primary)]">
                        {{ plugin.manifest.name }}
                      </span>
                      <span class="rounded bg-[var(--sp-surface-elevated)] px-1.5 py-[1px] text-[10px] text-[var(--sp-text-secondary)]">
                        v{{ plugin.manifest.version }}
                      </span>
                      <span
                        v-if="plugin.isSample"
                        class="rounded bg-[var(--sp-accent-soft)] px-1.5 py-[1px] text-[10px] font-medium text-[var(--sp-accent-text)]"
                      >
                        内置
                      </span>
                      <span
                        v-if="plugin.error"
                        class="rounded bg-[var(--sp-danger-soft)] px-1.5 py-[1px] text-[10px] font-medium text-[var(--sp-danger)]"
                      >
                        无法加载
                      </span>
                    </div>

                    <p v-if="plugin.manifest.description" class="text-[11.5px] text-[var(--sp-text-secondary)]">
                      {{ plugin.manifest.description }}
                    </p>

                    <div class="flex flex-wrap items-center gap-1 pt-0.5">
                      <template v-if="plugin.manifest.permissions.length > 0">
                        <span
                          v-for="perm in plugin.manifest.permissions"
                          :key="perm"
                          :title="describePluginPermission(perm).description"
                          class="inline-flex items-center rounded border px-1.5 py-[1px] text-[10px] font-medium"
                          :class="permBadgeClass(perm)"
                        >
                          {{ describePluginPermission(perm).label }}
                        </span>
                      </template>
                      <span
                        v-else
                        class="inline-flex items-center rounded border border-[var(--sp-card-border)] bg-[var(--sp-surface-elevated)] px-1.5 py-[1px] text-[10px] text-[var(--sp-text-muted)]"
                      >
                        无特殊权限
                      </span>
                    </div>
                  </div>

                  <div class="flex shrink-0 items-center gap-2">
                    <SpSwitch
                      :model-value="plugin.enabled"
                      :disabled="Boolean(plugin.error)"
                      @update:model-value="handleTogglePlugin(plugin.manifest.id, $event)"
                    />
                    <button
                      type="button"
                      :aria-label="armedUninstallId === plugin.manifest.id ? '再次点击确认卸载' : '卸载扩展'"
                      :title="armedUninstallId === plugin.manifest.id ? '再次点击确认卸载' : '卸载扩展'"
                      class="inline-flex h-7 w-7 items-center justify-center rounded-[var(--sp-radius-control)] transition-all duration-150 cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-[var(--sp-accent)]"
                      :class="
                        armedUninstallId === plugin.manifest.id
                          ? 'bg-[var(--sp-danger)] text-white shadow-sm'
                          : 'text-[var(--sp-text-muted)] hover:bg-[var(--sp-danger-soft)] hover:text-[var(--sp-danger)]'
                      "
                      @click="handleUninstallPlugin(plugin)"
                    >
                      <Trash2 class="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              </div>

              <div
                v-else
                class="rounded-[var(--sp-radius-control)] border border-dashed border-[var(--sp-card-border)] py-6 text-center text-xs text-[var(--sp-text-muted)]"
              >
                暂无已安装的扩展卡片，点击上方「导入扩展」即可添加
              </div>
            </div>
          </template>
        </main>
      </SpScrollArea>
    </div>

    <SpModal
      :visible="restoreTarget !== null"
      title="恢复历史存档？"
      :description="
        restoreTarget
          ? `将把全部设置与侧栏卡片恢复到 ${formatBackupTime(restoreTarget.createdAtMs)}（包含 ${restoreTarget.cardCount} 张卡片）。`
          : ''
      "
      @close="restoreTarget = null"
    >
      <template #footer>
        <SpButton variant="ghost" @click="restoreTarget = null">取消</SpButton>
        <SpButton
          variant="primary"
          :disabled="backupBusy || !restoreTarget"
          @click="restoreTarget && confirmRestoreBackup(restoreTarget.id)"
        >
          确认恢复
        </SpButton>
      </template>
    </SpModal>

    <SpModal
      :visible="exitConfirmVisible"
      title="退出 SidePocket？"
      description="退出后悬浮胶囊和全局快捷键将暂停响应，你可以随时通过桌面或开始菜单重新启动。"
      @close="exitConfirmVisible = false"
    >
      <template #footer>
        <SpButton variant="ghost" @click="exitConfirmVisible = false">取消</SpButton>
        <SpButton variant="danger" @click="store.exitApp()">确认退出</SpButton>
      </template>
    </SpModal>

    <SpModal
      :visible="windowPickerVisible"
      title="选择正在运行的窗口"
      description="点击窗口条目即可将其进程加入或移出应用避让黑名单。"
      width-class="max-w-[460px]"
      @close="windowPickerVisible = false"
    >
      <div class="space-y-2.5">
        <div class="flex items-center gap-2">
          <SpInput v-model="windowSearch" placeholder="搜索窗口标题或进程名...">
            <template #prefix>
              <Search class="h-3.5 w-3.5" />
            </template>
          </SpInput>
          <SpIconButton label="刷新窗口列表" @click="refreshRunningWindows">
            <RefreshCw class="h-3.5 w-3.5" />
          </SpIconButton>
        </div>

        <div class="max-h-64 space-y-1 overflow-y-auto pr-1">
          <button
            v-for="win in filteredRunningWindows"
            :key="win.processName"
            type="button"
            class="flex w-full items-center justify-between gap-3 rounded-[var(--sp-radius-control)] border px-2.5 py-2 text-left transition-colors cursor-pointer"
            :class="
              store.state.excludedProcesses.includes(win.processName)
                ? 'border-[var(--sp-accent)] bg-[var(--sp-accent-soft)]'
                : 'border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] hover:bg-[var(--sp-surface-subtle-hover)]'
            "
            @click="toggleWindowInBlacklist(win)"
          >
            <div class="min-w-0 flex-1">
              <div class="truncate text-xs font-medium text-[var(--sp-text-primary)]">
                {{ win.windowTitle }}
              </div>
              <div class="mt-0.5 truncate font-mono text-[10.5px] text-[var(--sp-text-muted)]">
                {{ win.processName }}
              </div>
            </div>
            <span
              v-if="store.state.excludedProcesses.includes(win.processName)"
              class="inline-flex shrink-0 items-center gap-1 rounded-full bg-[var(--sp-accent)] px-2 py-0.5 text-[10.5px] font-medium text-white"
            >
              <Check class="h-3 w-3" />
              <span>已添加</span>
            </span>
            <span
              v-else
              class="shrink-0 text-[11px] font-medium text-[var(--sp-text-secondary)]"
            >
              + 添加
            </span>
          </button>

          <p
            v-if="filteredRunningWindows.length === 0"
            class="py-8 text-center text-xs text-[var(--sp-text-muted)]"
          >
            没有找到匹配的运行窗口
          </p>
        </div>
      </div>

      <template #footer>
        <SpButton variant="primary" size="sm" @click="windowPickerVisible = false">
          完成
        </SpButton>
      </template>
    </SpModal>

    <SpModal
      :visible="importPreview !== null"
      :title="
        importPreview
          ? importPreview.alreadyInstalled
            ? `覆盖更新扩展「${importPreview.manifest.name}」？`
            : `确认导入扩展「${importPreview.manifest.name}」？`
          : ''
      "
      width-class="max-w-[460px]"
      @close="closeImportPreview"
    >
      <div v-if="importPreview" class="space-y-3 text-xs">
        <div class="rounded-[var(--sp-radius-control)] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] p-3 space-y-1">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="font-semibold text-[var(--sp-text-primary)]">
              {{ importPreview.manifest.name }}
            </span>
            <span class="rounded bg-[var(--sp-surface-elevated)] px-1.5 py-[1px] text-[10px] text-[var(--sp-text-secondary)]">
              v{{ importPreview.manifest.version }}
            </span>
            <span
              v-if="importPreview.alreadyInstalled"
              class="rounded bg-[var(--sp-accent-soft)] px-1.5 py-[1px] text-[10px] text-[var(--sp-accent-text)]"
            >
              将覆盖现有 v{{ importPreview.existingVersion ?? '?' }}
            </span>
          </div>
          <div class="text-[11px] text-[var(--sp-text-muted)]">
            ID：{{ importPreview.manifest.id }}
            <span v-if="importPreview.manifest.author"> · 作者：{{ importPreview.manifest.author }}</span>
          </div>
          <p v-if="importPreview.manifest.description" class="pt-0.5 text-[11.5px] text-[var(--sp-text-secondary)]">
            {{ importPreview.manifest.description }}
          </p>
        </div>

        <div class="space-y-1.5">
          <div class="text-[11.5px] font-medium text-[var(--sp-text-primary)]">
            该扩展申请了以下权限：
          </div>
          <div
            v-if="importPreview.manifest.permissions.length > 0"
            class="max-h-44 space-y-1.5 overflow-y-auto pr-1"
          >
            <div
              v-for="perm in importPreview.manifest.permissions"
              :key="perm"
              class="flex items-start justify-between gap-2 rounded-[var(--sp-radius-control)] border px-2.5 py-2"
              :class="
                describePluginPermission(perm).risk === 'high'
                  ? 'border-[var(--sp-danger)]/35 bg-[var(--sp-danger-soft)]'
                  : describePluginPermission(perm).risk === 'elevated'
                    ? 'border-amber-500/35 bg-amber-500/10'
                    : 'border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)]'
              "
            >
              <div class="min-w-0 space-y-0.5">
                <div class="flex items-center gap-1.5">
                  <span class="font-medium text-[var(--sp-text-primary)]">
                    {{ describePluginPermission(perm).label }}
                  </span>
                  <span class="font-mono text-[10px] text-[var(--sp-text-muted)]">{{ perm }}</span>
                </div>
                <p class="text-[11px] text-[var(--sp-text-secondary)]">
                  {{ describePluginPermission(perm).description }}
                </p>
              </div>
              <span
                v-if="describePluginPermission(perm).risk === 'high'"
                class="shrink-0 rounded bg-[var(--sp-danger)] px-1.5 py-[1px] text-[10px] font-medium text-white"
              >
                高权限
              </span>
              <span
                v-else-if="describePluginPermission(perm).risk === 'elevated'"
                class="shrink-0 rounded bg-amber-500/20 px-1.5 py-[1px] text-[10px] font-medium text-amber-600 dark:text-amber-300"
              >
                网络
              </span>
            </div>
          </div>
          <div
            v-else
            class="rounded-[var(--sp-radius-control)] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2.5 py-2 text-[11.5px] text-[var(--sp-text-muted)]"
          >
            该扩展未申请任何系统权限，仅运行于隔离界面中。
          </div>
        </div>

        <div
          v-if="hasElevatedOrHighRisk(importPreview.manifest.permissions)"
          class="flex items-start gap-2 rounded-[var(--sp-radius-control)] border border-[var(--sp-danger)]/35 bg-[var(--sp-danger-soft)] p-2.5 text-[11px] text-[var(--sp-danger)]"
        >
          <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>请仅导入来源可信的扩展：网络、磁盘或命令执行权限允许扩展直接与外部主机或本机系统交互。</span>
        </div>
      </div>

      <template #footer>
        <SpButton variant="ghost" :disabled="pluginsBusy" @click="closeImportPreview">
          取消
        </SpButton>
        <SpButton variant="primary" :disabled="pluginsBusy" @click="confirmImportPreview">
          信任并导入
        </SpButton>
      </template>
    </SpModal>

    <SpContextMenu
      :visible="importMenu.visible"
      :x="importMenu.x"
      :y="importMenu.y"
      :items="importMenuItems"
      @close="importMenu.visible = false"
      @select="onImportMenuSelect"
    />

    <SpContextMenu
      :visible="pluginCardMenu.visible"
      :x="pluginCardMenu.x"
      :y="pluginCardMenu.y"
      :items="pluginCardMenuItems"
      @close="pluginCardMenu.visible = false"
      @select="onPluginCardMenuSelect"
    />

    <SpRecoveryModal
      :report="store.state.recovery"
      :busy="backupBusy"
      @restore="confirmRestoreBackup"
      @dismiss="handleDismissRecovery"
    />

    <SpToastHost />
  </div>
</template>
