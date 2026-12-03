<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  AlertTriangle,
  CheckCircle2,
  FolderOpen,
  HardDrive,
  Minus,
  Settings2,
  Trash2,
  X,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpButton from '@/components/ui/SpButton.vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import SpSwitch from '@/components/ui/SpSwitch.vue'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type { UninstallInfo, UninstallResult } from '@/types/app'

const store = useAppStore()
const currentWin = getCurrentWindow()

const loading = ref(true)
const info = ref<UninstallInfo | null>(null)
const removeConfig = ref(false)
const removeVault = ref(false)
const confirmArmed = ref(false)
const running = ref(false)
const progressPercent = ref(0)
const progressLabel = ref('准备卸载...')
const errorMessage = ref('')
const result = ref<UninstallResult | null>(null)

let unlistenProgress: (() => void) | null = null

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return '0 B'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`
}

const configTotalBytes = computed(() => {
  if (!info.value) return 0
  return info.value.configDir.sizeBytes + info.value.totalCacheBytes
})

async function handleMinimize() {
  await currentWin.minimize()
}

async function handleClose() {
  if (result.value) {
    await ipc.finishUninstallAndExit(result.value.pendingCacheDirs)
    return
  }
  await currentWin.close()
}

async function openDir(path: string) {
  errorMessage.value = ''
  try {
    await ipc.openPathInExplorer(path)
  } catch (err) {
    errorMessage.value = String(err)
  }
}

async function handleStartUninstall() {
  if (running.value) return
  if ((removeConfig.value || removeVault.value) && !confirmArmed.value) {
    confirmArmed.value = true
    return
  }

  confirmArmed.value = false
  errorMessage.value = ''
  running.value = true
  progressPercent.value = 6
  progressLabel.value = '正在准备卸载...'

  try {
    const res = await ipc.runUninstall({
      removeConfig: removeConfig.value,
      removeVault: removeVault.value,
    })
    result.value = res
    progressPercent.value = 100
  } catch (err) {
    errorMessage.value = String(err)
  } finally {
    running.value = false
  }
}

async function handleFinishAndExit() {
  await ipc.finishUninstallAndExit(result.value?.pendingCacheDirs)
}

onMounted(async () => {
  void store.init()
  unlistenProgress = await ipc.onUninstallProgress((ev) => {
    progressPercent.value = ev.percent
    progressLabel.value = ev.label
  })
  try {
    info.value = await ipc.getUninstallInfo()
  } catch (err) {
    errorMessage.value = String(err)
  } finally {
    loading.value = false
  }
})

onBeforeUnmount(() => {
  unlistenProgress?.()
  store.dispose()
})
</script>

<template>
  <div class="flex h-full w-full flex-col overflow-hidden rounded-[12px] border border-[var(--sp-drawer-border)] bg-[var(--sp-drawer-panel-bg)] text-[var(--sp-text-primary)]">
    <header
      data-tauri-drag-region
      class="flex h-11 shrink-0 items-center justify-between border-b border-[var(--sp-card-border)] px-4"
    >
      <div data-tauri-drag-region class="flex items-center gap-2.5">
        <SidePocketMark :size="20" />
        <span data-tauri-drag-region class="text-[13.5px] font-semibold">
          卸载 SidePocket
        </span>
        <span
          v-if="info?.version"
          data-tauri-drag-region
          class="rounded-full bg-[var(--sp-surface-subtle)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--sp-text-muted)]"
        >
          v{{ info.version }}
        </span>
      </div>

      <div class="flex items-center gap-1">
        <SpIconButton v-if="!running" label="最小化" @click="handleMinimize">
          <Minus class="h-3.5 w-3.5" />
        </SpIconButton>
        <SpIconButton label="关闭窗口" danger :disabled="running" @click="handleClose">
          <X class="h-3.5 w-3.5" />
        </SpIconButton>
      </div>
    </header>

    <SpScrollArea class="min-h-0 flex-1" content-class="p-5 space-y-4">
      <div v-if="loading" class="flex h-56 items-center justify-center text-xs text-[var(--sp-text-muted)]">
        正在读取安装目录与数据路径...
      </div>

      <template v-else-if="result">
        <div class="sp-glass-card rounded-[var(--sp-radius-card)] p-4">
          <div class="flex items-start gap-3">
            <CheckCircle2 class="mt-0.5 h-5 w-5 shrink-0 text-[var(--sp-success)]" />
            <div class="min-w-0 flex-1 space-y-1">
              <div class="text-sm font-semibold text-[var(--sp-text-primary)]">
                卸载准备已完成
              </div>
              <p class="text-xs leading-relaxed text-[var(--sp-text-secondary)]">
                点击下方「完成并删除程序」后，窗口会立即退出并在后台移除主程序文件
                <span class="font-mono text-[11px] text-[var(--sp-text-primary)]">{{ result.exePath }}</span>。
              </p>
            </div>
          </div>

          <div class="mt-3 space-y-1.5 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-3 text-xs text-[var(--sp-text-secondary)]">
            <div v-for="item in result.removedItems" :key="item" class="flex items-center gap-2">
              <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--sp-success)]" />
              <span>{{ item }}</span>
            </div>
          </div>

          <div
            v-if="result.warnings.length > 0"
            class="mt-3 space-y-1 rounded-[var(--sp-radius-control)] border border-[var(--sp-warning)]/30 bg-[var(--sp-warning-soft)] p-3 text-xs text-[var(--sp-warning)]"
          >
            <div v-for="warn in result.warnings" :key="warn">{{ warn }}</div>
          </div>
        </div>
      </template>

      <template v-else-if="info">
        <!-- 主程序路径概览 -->
        <div class="sp-glass-card rounded-[var(--sp-radius-card)] p-3.5 space-y-2">
          <div class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-2 text-xs font-semibold text-[var(--sp-text-primary)]">
              <HardDrive class="h-4 w-4 text-[var(--sp-accent-text)]" />
              <span>程序安装位置</span>
            </div>
            <div class="flex items-center gap-2">
              <span class="text-[11px] text-[var(--sp-text-muted)]">
                {{ formatBytes(info.installSizeBytes) }}
              </span>
              <SpButton size="sm" variant="ghost" @click="openDir(info.installDir)">
                <FolderOpen class="h-3.5 w-3.5" />
                <span>打开目录</span>
              </SpButton>
            </div>
          </div>
          <div class="break-all rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--sp-text-secondary)] select-text">
            {{ info.installDir }}
          </div>
          <p class="text-[11px] text-[var(--sp-text-muted)]">
            将清理快捷方式、开机自启任务、卸载注册表，并在退出后删除主程序。
          </p>
        </div>

        <!-- 选项 1：配置与插件缓存 -->
        <div class="sp-glass-card rounded-[var(--sp-radius-card)] p-3.5 space-y-2.5">
          <div class="flex items-start justify-between gap-3">
            <div class="min-w-0 flex-1 space-y-1">
              <div class="flex items-center gap-2 text-[13px] font-semibold text-[var(--sp-text-primary)]">
                <Settings2 class="h-4 w-4 shrink-0 text-[var(--sp-accent-text)]" />
                <span>删除配置、空间布局、插件与缓存</span>
              </div>
              <p class="text-[11.5px] leading-relaxed text-[var(--sp-text-secondary)]">
                默认关闭，以便重装后保留你的空间卡片与设置。预计释放 {{ formatBytes(configTotalBytes) }}。
              </p>
            </div>
            <SpSwitch
              :model-value="removeConfig"
              :disabled="running"
              aria-label="删除配置与缓存"
              @update:model-value="removeConfig = $event; confirmArmed = false"
            />
          </div>

          <div class="flex items-center justify-between gap-2 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-2.5 py-1.5">
            <div class="min-w-0 flex-1 truncate font-mono text-[11px] text-[var(--sp-text-secondary)] select-text">
              {{ info.configDir.path }}
            </div>
            <SpButton size="sm" variant="ghost" @click="openDir(info.configDir.path)">
              <FolderOpen class="h-3.5 w-3.5" />
              <span>打开</span>
            </SpButton>
          </div>
          <div v-if="info.bootstrapDir" class="text-[11px] text-[var(--sp-text-muted)]">
            同时清理迁移引导文件：<span class="font-mono select-text">{{ info.bootstrapDir.path }}</span>
          </div>
        </div>

        <!-- 选项 2：收纳盒文件 (Vault) -->
        <div class="sp-glass-card rounded-[var(--sp-radius-card)] p-3.5 space-y-2.5">
          <div class="flex items-start justify-between gap-3">
            <div class="min-w-0 flex-1 space-y-1">
              <div class="flex items-center gap-2 text-[13px] font-semibold text-[var(--sp-text-primary)]">
                <Trash2 class="h-4 w-4 shrink-0 text-[var(--sp-danger)]" />
                <span>同时删除收纳盒文件（Vault）</span>
              </div>
              <p class="text-[11.5px] leading-relaxed text-[var(--sp-text-secondary)]">
                默认保留你的个人收纳文件（{{ info.vaultDir.exists ? formatBytes(info.vaultDir.sizeBytes) : '目录未创建' }}）。
              </p>
            </div>
            <SpSwitch
              :model-value="removeVault"
              :disabled="running"
              aria-label="同时删除收纳盒文件"
              @update:model-value="removeVault = $event; confirmArmed = false"
            />
          </div>

          <div class="flex items-center justify-between gap-2 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-2.5 py-1.5">
            <div class="min-w-0 flex-1 truncate font-mono text-[11px] text-[var(--sp-text-secondary)] select-text">
              {{ info.vaultDir.path }}
            </div>
            <SpButton size="sm" variant="ghost" @click="openDir(info.vaultDir.path)">
              <FolderOpen class="h-3.5 w-3.5" />
              <span>打开</span>
            </SpButton>
          </div>

          <div
            v-if="removeVault"
            class="flex items-center gap-2 rounded-[var(--sp-radius-control)] border border-[var(--sp-danger)]/35 bg-[var(--sp-danger-soft)] px-2.5 py-2 text-[11.5px] text-[var(--sp-danger)]"
          >
            <AlertTriangle class="h-4 w-4 shrink-0" />
            <span>开启后将永久删除上述收纳盒内的全部文件且不经过回收站，请确认已备份。</span>
          </div>
        </div>

        <div v-if="running" class="space-y-1.5 pt-1">
          <div class="flex items-center justify-between text-xs text-[var(--sp-text-secondary)]">
            <span>{{ progressLabel }}</span>
            <span class="font-mono">{{ progressPercent }}%</span>
          </div>
          <div class="h-2 w-full overflow-hidden rounded-full bg-[var(--sp-surface-subtle)]">
            <div
              class="h-full rounded-full bg-[var(--sp-danger)] transition-all duration-200"
              :style="{ width: `${progressPercent}%` }"
            />
          </div>
        </div>
      </template>

      <div
        v-if="errorMessage"
        class="flex items-center gap-2 rounded-[var(--sp-radius-control)] border border-[var(--sp-danger)]/35 bg-[var(--sp-danger-soft)] px-3 py-2 text-xs text-[var(--sp-danger)]"
      >
        <AlertTriangle class="h-4 w-4 shrink-0" />
        <span>{{ errorMessage }}</span>
      </div>
    </SpScrollArea>

    <footer class="flex shrink-0 items-center justify-between border-t border-[var(--sp-card-border)] px-5 py-3">
      <template v-if="result">
        <span class="text-xs text-[var(--sp-text-muted)]">程序即将自删除并退出</span>
        <SpButton variant="primary" @click="handleFinishAndExit">
          完成并删除程序
        </SpButton>
      </template>

      <template v-else>
        <span class="text-[11.5px] text-[var(--sp-text-muted)]">
          {{ confirmArmed ? '已勾选删除用户数据，请再次点击确认' : '仅重装或升级建议保留配置与收纳盒' }}
        </span>
        <div class="flex items-center gap-2">
          <SpButton variant="ghost" :disabled="running" @click="handleClose">
            取消
          </SpButton>
          <SpButton
            variant="danger"
            :disabled="loading || running || !info"
            @click="handleStartUninstall"
          >
            {{ running ? '正在清理...' : confirmArmed ? '确认彻底卸载' : '开始卸载' }}
          </SpButton>
        </div>
      </template>
    </footer>
  </div>
</template>
