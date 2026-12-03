<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  Database,
  Eye,
  FolderCog,
  Palette,
  Power,
  Puzzle,
  ShieldCheck,
  Sliders,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpButton from '@/components/ui/SpButton.vue'
import SpModal from '@/components/ui/SpModal.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import SpSegmented from '@/components/ui/SpSegmented.vue'
import SpSelect, { type SelectOption } from '@/components/ui/SpSelect.vue'
import SpSwitch from '@/components/ui/SpSwitch.vue'
import SpToastHost from '@/components/ui/SpToastHost.vue'
import SpWindowBar from '@/components/ui/SpWindowBar.vue'
import { useToast } from '@/composables/useToast'
import { useAppStore } from '@/stores/app'
import type { DockSide, ThemeMode, VisibilityPolicy } from '@/types/app'

type SectionId = 'general' | 'appearance' | 'display' | 'storage' | 'plugins'

const store = useAppStore()
const toast = useToast()

const activeSection = ref<SectionId>('general')
const exitConfirmVisible = ref(false)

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

function onStartupToggle(val: boolean) {
  void store.setLaunchOnStartup(val)
  toast.show(
    val
      ? '已记录开机自启偏好（将在 Phase 2 写入系统启动项）'
      : '已关闭开机自启',
  )
}

function onVisibilityChange(policy: VisibilityPolicy) {
  void store.setVisibilityPolicy(policy)
  toast.show('显示策略已更新（全屏与桌面引擎将于 Phase 2 接入）')
}

onMounted(() => {
  void store.init()
})

onBeforeUnmount(() => {
  store.dispose()
})
</script>

<template>
  <div class="h-full w-full p-[1px]">
    <div class="sp-glass-drawer flex h-full w-full flex-col overflow-hidden rounded-[14px]">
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
              class="flex w-full items-center gap-2.5 rounded-[9px] px-3 py-2 text-left text-[13px] font-medium transition-all cursor-pointer"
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
                无系统托盘设计 · 所有外观与停靠修改实时同步至全部窗口
              </p>
            </div>

            <!-- 常规与启动 -->
            <template v-if="activeSection === 'general'">
              <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-xl">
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
                      单实例唤醒保护
                    </div>
                    <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                      再次打开 SidePocket 程序时自动唤出侧栏抽屉，防止无托盘失联
                    </div>
                  </div>
                  <span class="rounded-full bg-[var(--sp-success-soft)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--sp-success)]">
                    已启用
                  </span>
                </div>
              </div>

              <div class="sp-glass-card flex items-center justify-between gap-4 rounded-xl p-4">
                <div>
                  <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                    测试侧栏抽屉
                  </div>
                  <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                    立即在屏幕边缘滑出 SidePocket 侧栏主界面
                  </div>
                </div>
                <SpButton variant="primary" size="sm" @click="store.openDrawer()">
                  立即展开侧栏
                </SpButton>
              </div>
            </template>

            <!-- 外观与主题 -->
            <template v-else-if="activeSection === 'appearance'">
              <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-xl">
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
              <div class="sp-glass-card divide-y divide-[var(--sp-card-border)] rounded-xl">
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
                      鼠标悬停自动展开
                    </div>
                    <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                      鼠标停留在悬浮胶囊上 200ms 自动展开侧栏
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
                      控制胶囊在全屏游戏、视频或工作窗口前的显示时机
                    </div>
                  </div>
                  <SpSelect
                    :model-value="store.state.visibilityPolicy"
                    :options="visibilityOptions"
                    @update:model-value="onVisibilityChange"
                  />
                </div>
              </div>
            </template>

            <!-- 空间与存档 -->
            <template v-else-if="activeSection === 'storage'">
              <div class="sp-glass-card space-y-3 rounded-xl p-4">
                <div class="flex items-start gap-3">
                  <FolderCog class="mt-0.5 h-4 w-4 shrink-0 text-[var(--sp-accent)]" />
                  <div>
                    <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                      真实本地空间托管（Vault）
                    </div>
                    <p class="mt-1 text-xs leading-relaxed text-[var(--sp-text-secondary)]">
                      默认目录为 <code class="rounded bg-[var(--sp-surface-subtle)] px-1.5 py-0.5">%USERPROFILE%\SidePocket\Vault</code>。拖入普通文件将移动/复制到该真实目录，拖入程序目录下的 .exe 将自动转为 .lnk 快捷方式以防破坏原程序。（Phase 3 启用）
                    </p>
                  </div>
                </div>
              </div>

              <div class="sp-glass-card space-y-3 rounded-xl p-4">
                <div class="flex items-start gap-3">
                  <ShieldCheck class="mt-0.5 h-4 w-4 shrink-0 text-[var(--sp-success)]" />
                  <div>
                    <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                      四层数据防丢失存档引擎
                    </div>
                    <p class="mt-1 text-xs leading-relaxed text-[var(--sp-text-secondary)]">
                      包含原子写盘、10 份滚动 SHA-256 校验快照、启动异常恢复提示向导与手动完整备份导出。（Phase 2 启用）
                    </p>
                  </div>
                </div>
              </div>
            </template>

            <!-- 插件管理 -->
            <template v-else-if="activeSection === 'plugins'">
              <div class="sp-glass-card space-y-3 rounded-xl p-4">
                <div class="text-[13px] font-medium text-[var(--sp-text-primary)]">
                  统一卡片插件引擎
                </div>
                <p class="text-xs leading-relaxed text-[var(--sp-text-secondary)]">
                  内置核心卡片（托管分组、文件夹映射、最近使用）与本地 plugins 目录下的外部插件共用同一套生命周期与主题感知 SDK。Phase 4 将开放导入外部插件与内置倒计时、语音备忘示例卡片。
                </p>
                <div class="grid grid-cols-3 gap-2 pt-1">
                  <div class="rounded-lg bg-[var(--sp-surface-subtle)] p-2.5">
                    <div class="text-xs font-medium text-[var(--sp-text-primary)]">core.pocket-group</div>
                    <div class="mt-0.5 text-[11px] text-[var(--sp-text-muted)]">托管空间分组</div>
                  </div>
                  <div class="rounded-lg bg-[var(--sp-surface-subtle)] p-2.5">
                    <div class="text-xs font-medium text-[var(--sp-text-primary)]">core.folder-mirror</div>
                    <div class="mt-0.5 text-[11px] text-[var(--sp-text-muted)]">外部文件夹映射</div>
                  </div>
                  <div class="rounded-lg bg-[var(--sp-surface-subtle)] p-2.5">
                    <div class="text-xs font-medium text-[var(--sp-text-primary)]">core.recent</div>
                    <div class="mt-0.5 text-[11px] text-[var(--sp-text-muted)]">最近使用记录</div>
                  </div>
                </div>
              </div>
            </template>
          </main>
        </SpScrollArea>
      </div>
    </div>

    <!-- 自定义退出确认弹窗（非原生 confirm） -->
    <SpModal
      :visible="exitConfirmVisible"
      title="退出 SidePocket？"
      description="退出后悬浮胶囊和侧栏快捷键将暂停响应，你可以随时通过桌面或开始菜单重新启动。"
      @close="exitConfirmVisible = false"
    >
      <template #footer>
        <SpButton variant="ghost" @click="exitConfirmVisible = false">
          取消
        </SpButton>
        <SpButton variant="danger" @click="store.exitApp()">
          确认退出
        </SpButton>
      </template>
    </SpModal>

    <SpToastHost />
  </div>
</template>
