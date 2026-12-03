<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  AlertTriangle,
  AppWindow,
  Archive,
  Check,
  Crosshair,
  Database,
  Download,
  Eye,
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
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type {
  BackupSummary,
  DockSide,
  FileOpenMode,
  InstalledPluginInfo,
  RunningWindowInfo,
  ThemeMode,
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
const pluginsBusy = ref(false)
const armedUninstallId = ref<string | null>(null)
let armUninstallTimer: number | undefined
let unlistenPlugins: (() => void) | null = null

const navItems: { id: SectionId; label: string; icon: unknown }[] = [
  { id: 'general', label: '常规与启动', icon: Sliders },
  { id: 'appearance', label: '外观与主题', icon: Palette },
  { id: 'display', label: '显示与停靠', icon: Eye },
  { id: 'storage', label: '空间与存档', icon: Database },
  { id: 'plugins', label: '插件管理', icon: Puzzle },
]

const themeOptions: { value: ThemeMode; label: string }[] = [
  { value: 'system', label: '跟随系统' },
  { value: 'dark', label: '深色' },
  { value: 'light', label: '浅色' },
]

const widthOptions = [
  { value: 320, label: '紧凑 320' },
  { value: 352, label: '标准 352' },
  { value: 392, label: '宽敞 392' },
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

const monitorOptions = computed<SelectOption[]>(() => {
  const list: SelectOption[] = [
    {
      value: '__primary__',
      label: '跟随主显示器',
      description: '自动停靠在 Windows 主屏幕上',
    },
  ]
  for (const m of store.state.monitors) {
    list.push({
      value: m.name,
      label: m.label,
      description: `DPI 缩放 ${Math.round(m.scale * 100)}%`,
    })
  }
  return list
})

const selectedMonitorValue = computed(() => store.state.dockMonitor ?? '__primary__')

const visibilityOptions: SelectOption<VisibilityPolicy>[] = [
  {
    value: 'non-fullscreen',
    label: '非全屏时显示（默认）',
    description: '检测到全屏游戏或全屏视频时自动隐匿胶囊',
  },
  {
    value: 'desktop-only',
    label: '仅在桌面显示',
    description: '仅当位于桌面或窗口全部最小化时展示悬浮胶囊',
  },
  {
    value: 'hidden',
    label: '隐藏悬浮胶囊',
    description: '仅通过全局快捷键或单实例唤醒侧栏抽屉',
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
    toast.show('已创建新的 SHA-256 校验存档', 'success')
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
    toast.show('配置已成功恢复', 'success')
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
    toast.show('已使用默认配置重建并更新校验清单')
  } finally {
    backupBusy.value = false
  }
}

async function handleExportBackup() {
  try {
    const savedPath = await ipc.exportBackupDialog()
    if (savedPath) {
      toast.show('备份文件已导出', 'success')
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
      toast.show('已从外部备份包导入并生效', 'success')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleChangeVaultPath() {
  try {
    const path = await ipc.setVaultPathDialog()
    if (path) {
      toast.show('Vault 托管空间根目录已更新', 'success')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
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

async function refreshInstalledPlugins() {
  try {
    installedPlugins.value = await ipc.listInstalledPlugins()
  } catch {
    // ignore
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

async function handleImportPlugin() {
  pluginsBusy.value = true
  try {
    const info = await ipc.importPluginDialog()
    if (info) {
      await refreshInstalledPlugins()
      toast.show(`已导入插件「${info.manifest.name}」v${info.manifest.version}`, 'success')
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    pluginsBusy.value = false
  }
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
    toast.show(`已卸载插件「${plugin.manifest.name}」`, 'danger')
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
  await Promise.all([refreshBackups(), refreshInstalledPlugins()])
  unlistenPlugins = await ipc.onPluginsChanged(() => {
    void refreshInstalledPlugins()
  })
})

onBeforeUnmount(() => {
  window.clearTimeout(armUninstallTimer)
  unlistenPlugins?.()
  store.dispose()
})
</script>

<template>
  <!-- 贴合 Windows 11 原生 DWM 圆角与 Acrylic，无多余外边框与内边距避免双圈轮廓 -->
  <div class="flex h-full w-full flex-col overflow-hidden bg-[var(--sp-drawer-bg)]">
    <SpWindowBar title="SidePocket 设置" subtitle="v0.1.0">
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
            <p class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
              无系统托盘设计 · 所有变更自动原子写盘并实时同步至全部窗口
            </p>
          </div>

          <!-- 常规与启动 -->
          <template v-if="activeSection === 'general'">
            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    开机自动启动
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    登录 Windows 后静默贴边启动悬浮胶囊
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
                    文件与文件夹打开方式
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    控制侧栏文件卡片与最近使用中的打开方式（默认双击，贴近桌面操作习惯）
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
                      <span>快捷搜索浮窗快捷键</span>
                      <span
                        v-if="!store.state.shortcutError"
                        class="rounded-full bg-[var(--sp-success-soft)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--sp-success)]"
                      >
                        已生效
                      </span>
                      <span
                        v-else
                        class="rounded-full bg-[var(--sp-danger-soft)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--sp-danger)]"
                      >
                        未生效 / 冲突
                      </span>
                    </div>
                    <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                      默认 Alt+Space 在屏幕中央唤出快速搜索（若与 PowerToys / 系统菜单冲突，可点击右侧录制或恢复默认）
                    </div>
                  </div>
                  <div class="flex shrink-0 items-center gap-2">
                    <SpButton
                      v-if="store.state.globalShortcut !== 'Alt+Space'"
                      size="sm"
                      variant="ghost"
                      @click="onShortcutChange('Alt+Space')"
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

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    单实例唤醒保护
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    再次运行程序自动唤出侧栏抽屉，防止无托盘失联
                  </div>
                </div>
                <span class="rounded-full bg-[var(--sp-success-soft)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--sp-success)]">
                  已启用
                </span>
              </div>
            </div>

            <div class="sp-glass-card flex items-center justify-between gap-4 rounded-[var(--sp-radius-card)] p-4">
              <div>
                <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                  快速预览入口
                </div>
                <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                  立即预览居中快速搜索浮窗或边缘侧栏抽屉
                </div>
              </div>
              <div class="flex shrink-0 items-center gap-2">
                <SpButton variant="secondary" size="sm" @click="store.openLauncher()">
                  <Search class="h-3.5 w-3.5" />
                  <span>快捷搜索</span>
                </SpButton>
                <SpButton variant="primary" size="sm" @click="store.openDrawer(false)">
                  展开侧栏
                </SpButton>
              </div>
            </div>
          </template>

          <!-- 外观与主题 -->
          <template v-else-if="activeSection === 'appearance'">
            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    颜色主题
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    同步更新侧栏毛玻璃底色、Windows DWM 与所有卡片插件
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
                    侧栏抽屉宽度
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    调节展开后侧栏抽屉的逻辑像素宽度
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

          <!-- 显示与停靠 -->
          <template v-else-if="activeSection === 'display'">
            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    停靠显示器
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    支持多屏不同分辨率与独立 DPI 缩放；也可直接拖住胶囊跨越屏幕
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
                    屏幕停靠边缘
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    也可以直接按住悬浮胶囊底部 6 点握把拖过屏幕中线换边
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
                    鼠标悬停自动滑出侧栏
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    鼠标放到悬浮胶囊上 120ms 平滑滑出，移开鼠标自动收起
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
                    胶囊显示避让策略
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    实时监测全屏应用、桌面状态与进程黑名单，避免胶囊遮挡前景窗口
                  </div>
                </div>
                <SpSelect
                  :model-value="store.state.visibilityPolicy"
                  :options="visibilityOptions"
                  @update:model-value="onVisibilityChange"
                />
              </div>
            </div>

            <!-- 进程避让黑名单 -->
            <div class="sp-glass-card space-y-3 rounded-[var(--sp-radius-card)] p-4">
              <div class="flex flex-wrap items-start justify-between gap-2">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    应用避让黑名单
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    当以下进程位于前台窗口时自动隐藏悬浮胶囊（点击屏幕窗口或直接从列表勾选）
                  </div>
                </div>

                <div class="flex shrink-0 items-center gap-1.5">
                  <SpButton size="sm" variant="secondary" @click="openWindowPicker">
                    <AppWindow class="h-3.5 w-3.5" />
                    <span>选择窗口</span>
                  </SpButton>
                  <SpButton
                    size="sm"
                    variant="primary"
                    :disabled="capturingWindow"
                    @click="handleCaptureWindow"
                  >
                    <Crosshair class="h-3.5 w-3.5" />
                    <span>{{ capturingWindow ? '等待点击...' : '点击捕获' }}</span>
                  </SpButton>
                </div>
              </div>

              <div class="flex items-center gap-2">
                <SpInput
                  v-model="processInput"
                  placeholder="或手动输入进程名（如 obs64.exe、game.exe）..."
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

          <!-- 空间与存档 -->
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
                        ? '检测到配置校验异常'
                        : '数据完整性正常 · SHA-256 已校验'
                    }}
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    原子写入保护 + 自动保留最近 10 份滚动快照，损坏绝不静默丢失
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
                <span>立即存档</span>
              </SpButton>
            </div>

            <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-[var(--sp-radius-card)]">
              <div class="flex items-center justify-between gap-4 p-4">
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2 text-[13px] font-medium text-[var(--sp-text-primary)]">
                    <FolderCog class="h-4 w-4 text-[var(--sp-accent)]" />
                    <span>本地托管空间路径（Vault）</span>
                  </div>
                  <div class="mt-1 truncate text-xs text-[var(--sp-text-muted)]">
                    {{ store.state.vaultPath }}
                  </div>
                </div>
                <div class="flex shrink-0 items-center gap-2">
                  <SpButton size="sm" variant="secondary" @click="handleOpenVaultDir">
                    <span>打开</span>
                  </SpButton>
                  <SpButton size="sm" variant="secondary" @click="handleChangeVaultPath">
                    <span>更改</span>
                  </SpButton>
                </div>
              </div>

              <div class="flex items-center justify-between gap-4 p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    拖入文件默认行为
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    拖入时按住 Ctrl 可临时复制；从程序安装目录拖入 .exe 始终自动创建 .lnk 快捷方式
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
                    手动导出与导入配置
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    导出或还原包含完整设置、空间卡片与 SHA-256 签名的 `.spbackup.json`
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
                  滚动存档快照（{{ backups.length }} / 10）
                </span>
                <span class="text-[11px] text-[var(--sp-text-muted)]">
                  每次卡片变动或手动创建自动校验归档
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
                        {{ b.reason }}
                      </span>
                      <span
                        v-if="!b.valid"
                        class="rounded bg-[var(--sp-danger-soft)] px-1.5 py-[1px] text-[10px] text-[var(--sp-danger)]"
                      >
                        校验失败
                      </span>
                    </div>
                    <div class="mt-0.5 text-[11px] text-[var(--sp-text-muted)]">
                      包含 {{ b.cardCount }} 张卡片配置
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
                暂无历史快照
              </p>
            </div>
          </template>

          <!-- 插件管理 -->
          <template v-else-if="activeSection === 'plugins'">
            <div class="sp-glass-card space-y-3 rounded-[var(--sp-radius-card)] p-4">
              <div class="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    统一卡片插件引擎
                  </div>
                  <p class="mt-0.5 text-xs text-[var(--sp-text-secondary)]">
                    外部 JS/CSS 插件运行于 Shadow DOM 沙箱与权限校验通道中，随系统主题自动切换
                  </p>
                </div>

                <div class="flex shrink-0 items-center gap-2">
                  <SpButton
                    size="sm"
                    variant="secondary"
                    :disabled="pluginsBusy"
                    @click="handleImportPlugin"
                  >
                    <Upload class="h-3.5 w-3.5" />
                    <span>导入插件文件夹</span>
                  </SpButton>
                  <SpButton size="sm" variant="secondary" @click="handleOpenPluginsDir">
                    <FolderOpen class="h-3.5 w-3.5" />
                    <span>打开插件目录</span>
                  </SpButton>
                  <SpIconButton label="刷新插件列表" @click="refreshInstalledPlugins">
                    <RefreshCw class="h-3.5 w-3.5" />
                  </SpIconButton>
                </div>
              </div>

              <div class="grid grid-cols-3 gap-2 pt-1">
                <div class="rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-2.5">
                  <div class="text-xs font-medium text-[var(--sp-text-primary)]">core.pocket-group</div>
                  <div class="mt-0.5 text-[11px] text-[var(--sp-text-muted)]">托管空间分组（内置）</div>
                </div>
                <div class="rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-2.5">
                  <div class="text-xs font-medium text-[var(--sp-text-primary)]">core.folder-mirror</div>
                  <div class="mt-0.5 text-[11px] text-[var(--sp-text-muted)]">外部文件夹映射（内置）</div>
                </div>
                <div class="rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-2.5">
                  <div class="text-xs font-medium text-[var(--sp-text-primary)]">core.recent</div>
                  <div class="mt-0.5 text-[11px] text-[var(--sp-text-muted)]">最近使用记录（内置）</div>
                </div>
              </div>
            </div>

            <div class="sp-glass-card space-y-2.5 rounded-[var(--sp-radius-card)] p-4">
              <div class="flex items-center justify-between">
                <span class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                  已安装外部插件（{{ installedPlugins.length }}）
                </span>
                <span class="text-[11px] text-[var(--sp-text-muted)]">
                  启用后可在侧栏「添加卡片」中实例化
                </span>
              </div>

              <div v-if="installedPlugins.length > 0" class="space-y-2">
                <div
                  v-for="plugin in installedPlugins"
                  :key="plugin.manifest.id"
                  class="flex items-start justify-between gap-3 rounded-[var(--sp-radius-control)] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] p-3"
                >
                  <div class="min-w-0 flex-1 space-y-1">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <span class="text-xs font-semibold text-[var(--sp-text-primary)]">
                        {{ plugin.manifest.name }}
                      </span>
                      <span class="rounded bg-[var(--sp-surface-elevated)] px-1.5 py-[1px] font-mono text-[10px] text-[var(--sp-text-secondary)]">
                        v{{ plugin.manifest.version }}
                      </span>
                      <span
                        v-if="plugin.isSample"
                        class="rounded bg-[var(--sp-accent-soft)] px-1.5 py-[1px] text-[10px] font-medium text-[var(--sp-accent-text)]"
                      >
                        内置样例
                      </span>
                      <span
                        v-if="plugin.error"
                        class="rounded bg-[var(--sp-danger-soft)] px-1.5 py-[1px] text-[10px] font-medium text-[var(--sp-danger)]"
                      >
                        异常：{{ plugin.error }}
                      </span>
                    </div>

                    <div class="font-mono text-[10.5px] text-[var(--sp-text-muted)]">
                      {{ plugin.manifest.id }}
                      <template v-if="plugin.manifest.author"> · {{ plugin.manifest.author }}</template>
                    </div>

                    <p v-if="plugin.manifest.description" class="text-[11.5px] text-[var(--sp-text-secondary)]">
                      {{ plugin.manifest.description }}
                    </p>

                    <div v-if="plugin.manifest.permissions.length > 0" class="flex flex-wrap gap-1 pt-0.5">
                      <span
                        v-for="perm in plugin.manifest.permissions"
                        :key="perm"
                        class="rounded border border-[var(--sp-card-border)] px-1.5 py-[1px] font-mono text-[10px] text-[var(--sp-text-muted)]"
                      >
                        {{ perm }}
                      </span>
                    </div>
                  </div>

                  <div class="flex shrink-0 items-center gap-2.5">
                    <SpSwitch
                      :model-value="plugin.enabled"
                      :disabled="Boolean(plugin.error)"
                      @update:model-value="handleTogglePlugin(plugin.manifest.id, $event)"
                    />
                    <SpButton
                      size="sm"
                      :variant="armedUninstallId === plugin.manifest.id ? 'danger' : 'ghost'"
                      @click="handleUninstallPlugin(plugin)"
                    >
                      <Trash2 class="h-3.5 w-3.5" />
                      <span>
                        {{ armedUninstallId === plugin.manifest.id ? '确认卸载' : '卸载' }}
                      </span>
                    </SpButton>
                  </div>
                </div>
              </div>

              <div
                v-else
                class="rounded-[var(--sp-radius-control)] border border-dashed border-[var(--sp-card-border)] py-6 text-center text-xs text-[var(--sp-text-muted)]"
              >
                暂无外部插件，点击上方「导入插件文件夹」添加自定义卡片插件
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

    <SpRecoveryModal
      :report="store.state.recovery"
      :busy="backupBusy"
      @restore="confirmRestoreBackup"
      @dismiss="handleDismissRecovery"
    />

    <SpToastHost />
  </div>
</template>
