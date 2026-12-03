<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  Clock,
  Folder,
  FolderPlus,
  Mic,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Puzzle,
  Search,
  Settings,
  Sparkles,
  Timer,
  Trash2,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpButton from '@/components/ui/SpButton.vue'
import SpContextMenu from '@/components/ui/SpContextMenu.vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpInput from '@/components/ui/SpInput.vue'
import SpModal from '@/components/ui/SpModal.vue'
import SpRecoveryModal from '@/components/ui/SpRecoveryModal.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import SpToastHost from '@/components/ui/SpToastHost.vue'
import { useToast } from '@/composables/useToast'
import { useAppStore } from '@/stores/app'
import type { CardInstance, ContextMenuItem } from '@/types/app'

interface AddablePlugin {
  pluginId: string
  name: string
  desc: string
  defaultTitle: string
  icon: unknown
  available: boolean
}

const store = useAppStore()
const toast = useToast()

const searchQuery = ref('')
const searchInputRef = ref<InstanceType<typeof SpInput> | null>(null)
const pickerOpen = ref(false)
const pickerEl = ref<HTMLElement | null>(null)
const recoveryBusy = ref(false)

const renameDialog = ref<{
  visible: boolean
  cardId: string
  title: string
}>({
  visible: false,
  cardId: '',
  title: '',
})

const cardMenu = ref<{
  visible: boolean
  x: number
  y: number
  cardId: string | null
}>({
  visible: false,
  x: 0,
  y: 0,
  cardId: null,
})

const addablePlugins: AddablePlugin[] = [
  {
    pluginId: 'core.pocket-group',
    name: '托管空间分组',
    desc: '可自由拖入软件、文件与文件夹的本地托管卡片',
    defaultTitle: '新收纳分组',
    icon: FolderPlus,
    available: true,
  },
  {
    pluginId: 'core.folder-mirror',
    name: '外部文件夹映射',
    desc: '映射本机下载、桌面或项目目录，实时同步更新',
    defaultTitle: '目录映射',
    icon: Folder,
    available: true,
  },
  {
    pluginId: 'core.recent',
    name: '最近使用',
    desc: '自动汇总近期频繁打开的应用与文档',
    defaultTitle: '最近使用',
    icon: Clock,
    available: true,
  },
  {
    pluginId: 'sample.countdown',
    name: '倒计时插件',
    desc: 'Phase 4 开放外部插件目录后可用',
    defaultTitle: '倒计时',
    icon: Timer,
    available: false,
  },
  {
    pluginId: 'sample.voice-memo',
    name: '语音备忘插件',
    desc: 'Phase 4 开放外部插件目录后可用',
    defaultTitle: '语音备忘',
    icon: Mic,
    available: false,
  },
]

const pluginBadgeMap: Record<string, string> = {
  'core.pocket-group': '托管空间',
  'core.folder-mirror': '目录映射',
  'core.recent': '最近使用',
}

const activeSpaceId = computed(() => store.state.workspace.activeSpaceId || 'common')

const activeSpaceCards = computed(() =>
  store.state.workspace.cards.filter((c) => c.spaceId === activeSpaceId.value),
)

const filteredCards = computed(() => {
  const q = searchQuery.value.trim().toLowerCase()
  return activeSpaceCards.value.filter((c) => {
    if (!q) return true
    const badge = pluginBadgeMap[c.pluginId] ?? c.pluginId
    return c.title.toLowerCase().includes(q) || badge.toLowerCase().includes(q)
  })
})

const cardMenuItems = computed<ContextMenuItem[]>(() => {
  const card = activeSpaceCards.value.find((c) => c.id === cardMenu.value.cardId)
  if (!card) return []
  const idx = activeSpaceCards.value.findIndex((c) => c.id === card.id)
  return [
    { id: 'rename', label: '重命名卡片', icon: Pencil },
    {
      id: 'collapse',
      label: card.collapsed ? '展开卡片' : '折叠卡片',
      icon: ChevronDown,
    },
    {
      id: 'move-up',
      label: '上移卡片',
      icon: ArrowUp,
      disabled: idx <= 0,
    },
    {
      id: 'move-down',
      label: '下移卡片',
      icon: ArrowDown,
      disabled: idx >= activeSpaceCards.value.length - 1,
    },
    { id: 'div-1', label: '', divider: true },
    {
      id: 'delete',
      label: '移除卡片',
      icon: Trash2,
      danger: true,
    },
  ]
})

function openCardContextMenu(e: MouseEvent, cardId: string) {
  e.preventDefault()
  cardMenu.value = {
    visible: true,
    x: e.clientX,
    y: e.clientY,
    cardId,
  }
}

async function onCardMenuSelect(actionId: string) {
  const card = activeSpaceCards.value.find((c) => c.id === cardMenu.value.cardId)
  if (!card) return
  if (actionId === 'rename') {
    renameDialog.value = { visible: true, cardId: card.id, title: card.title }
  } else if (actionId === 'collapse') {
    await store.updateCard(card.id, { collapsed: !card.collapsed })
  } else if (actionId === 'move-up') {
    await store.moveCard(card.id, 'up')
  } else if (actionId === 'move-down') {
    await store.moveCard(card.id, 'down')
  } else if (actionId === 'delete') {
    await store.deleteCard(card.id)
    toast.show(`已移除「${card.title}」`)
  }
}

async function submitRename() {
  const trimmed = renameDialog.value.title.trim()
  if (!trimmed) {
    toast.show('卡片名称不能为空', 'warning')
    return
  }
  await store.updateCard(renameDialog.value.cardId, { title: trimmed })
  renameDialog.value.visible = false
  toast.show('卡片已重命名')
}

async function handlePickPlugin(plugin: AddablePlugin) {
  if (!plugin.available) {
    toast.show(`${plugin.name}将在 Phase 4 插件引擎上线后开放`)
    return
  }
  const sameCount = activeSpaceCards.value.filter(
    (c) => c.pluginId === plugin.pluginId,
  ).length
  const title = sameCount > 0 ? `${plugin.defaultTitle} ${sameCount + 1}` : plugin.defaultTitle
  await store.addCard(activeSpaceId.value, plugin.pluginId, title, {})
  pickerOpen.value = false
  toast.show(`已添加卡片「${title}」`, 'success')
}

async function setCardViewMode(card: CardInstance, viewMode: 'grid' | 'list') {
  if (card.viewMode === viewMode) return
  await store.updateCard(card.id, { viewMode })
}

async function toggleCardCollapsed(card: CardInstance) {
  await store.updateCard(card.id, { collapsed: !card.collapsed })
}

function togglePin() {
  const next = !store.state.drawerPinned
  void store.setDrawerPinned(next)
  toast.show(next ? '已钉住侧栏，失焦不会自动收起' : '已取消钉住')
}

function handleOutsidePicker(e: PointerEvent) {
  if (!pickerOpen.value) return
  if (pickerEl.value && !pickerEl.value.contains(e.target as Node)) {
    pickerOpen.value = false
  }
}

function handleKeydown(e: KeyboardEvent) {
  if (
    (e.ctrlKey && e.key.toLowerCase() === 'k') ||
    (e.key === '/' && document.activeElement?.tagName !== 'INPUT')
  ) {
    e.preventDefault()
    searchInputRef.value?.focus()
    return
  }
  if (e.key === 'Escape') {
    if (pickerOpen.value) {
      pickerOpen.value = false
      return
    }
    if (renameDialog.value.visible) {
      renameDialog.value.visible = false
      return
    }
    if (!store.state.drawerPinned && !cardMenu.value.visible) {
      void store.closeDrawer()
    }
  }
}

async function handleRestoreBackup(backupId: string) {
  recoveryBusy.value = true
  try {
    await store.restoreBackup(backupId)
    toast.show('已成功从历史快照恢复配置', 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    recoveryBusy.value = false
  }
}

async function handleDismissRecovery() {
  recoveryBusy.value = true
  try {
    await store.dismissRecovery()
    toast.show('已使用默认配置重建并更新校验清单')
  } finally {
    recoveryBusy.value = false
  }
}

const samplePocketSlots = [
  { name: '拖入软件/文档', hint: '自动提取高清图标' },
  { name: '新建文件夹', hint: '本地 Vault 真实目录' },
  { name: '.exe 智能护栏', hint: '自动创建 .lnk 快捷方式' },
  { name: '支持右键管理', hint: '回收站安全删除' },
]

const sampleMirrorItems = [
  { name: '映射本机真实目录（如下载、桌面）', time: '实时监听 · Phase 3 接入' },
  { name: '支持卡片内直接浏览子文件夹与打开', time: '双模式网格 / 列表' },
]

onMounted(() => {
  void store.init()
  window.addEventListener('keydown', handleKeydown)
  window.addEventListener('pointerdown', handleOutsidePicker)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleKeydown)
  window.removeEventListener('pointerdown', handleOutsidePicker)
  store.dispose()
})
</script>

<template>
  <!-- 全高贴边大侧栏：无圆角、无外边距、仅向内侧保留 1px 细边 -->
  <aside
    class="sp-glass-drawer flex h-full w-full flex-col overflow-hidden rounded-none border-y-0"
    :class="
      store.state.dockSide === 'right'
        ? 'border-l border-r-0'
        : 'border-r border-l-0'
    "
  >
    <!-- 顶部栏：已移除关闭图标 -->
    <header class="flex h-12 shrink-0 items-center justify-between px-3.5 pt-1">
      <div class="flex items-center gap-2">
        <SidePocketMark :size="20" />
        <span class="text-[14px] font-semibold tracking-tight text-[var(--sp-text-primary)]">
          SidePocket
        </span>
        <span
          class="rounded-md bg-[var(--sp-surface-subtle)] px-1.5 py-[1px] text-[10px] font-semibold text-[var(--sp-text-muted)]"
        >
          Lite
        </span>
      </div>

      <div class="flex items-center gap-1">
        <SpIconButton
          :label="store.state.drawerPinned ? '取消钉住' : '钉住侧栏'"
          :active="store.state.drawerPinned"
          @click="togglePin"
        >
          <PinOff v-if="store.state.drawerPinned" class="h-3.5 w-3.5" />
          <Pin v-else class="h-3.5 w-3.5" />
        </SpIconButton>
        <SpIconButton label="打开设置" @click="store.openSettings()">
          <Settings class="h-3.5 w-3.5" />
        </SpIconButton>
      </div>
    </header>

    <!-- 空间标签 + 添加卡片选择器 + 搜索 -->
    <div class="shrink-0 space-y-2.5 px-3.5 pb-2.5">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-1 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-[3px]">
          <button
            v-for="space in store.state.workspace.spaces"
            :key="space.id"
            type="button"
            class="rounded-[6px] px-2.5 py-1 text-xs font-medium transition-all cursor-pointer"
            :class="
              activeSpaceId === space.id
                ? 'bg-[var(--sp-surface-elevated)] text-[var(--sp-text-primary)] shadow-sm'
                : 'text-[var(--sp-text-secondary)] hover:text-[var(--sp-text-primary)]'
            "
            @click="store.setActiveSpace(space.id)"
          >
            {{ space.name }}
          </button>
        </div>

        <div ref="pickerEl" class="relative">
          <button
            type="button"
            class="inline-flex h-7 items-center gap-1 rounded-[var(--sp-radius-control)] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2.5 text-[11px] font-medium text-[var(--sp-text-secondary)] transition-colors hover:bg-[var(--sp-surface-subtle-hover)] hover:text-[var(--sp-text-primary)] cursor-pointer"
            @click="pickerOpen = !pickerOpen"
          >
            <Plus class="h-3 w-3" />
            <span>添加卡片</span>
          </button>

          <Transition
            enter-active-class="transition duration-150 ease-out"
            enter-from-class="opacity-0 -translate-y-1 scale-95"
            enter-to-class="opacity-100 translate-y-0 scale-100"
            leave-active-class="transition duration-100 ease-in"
            leave-from-class="opacity-100 translate-y-0 scale-100"
            leave-to-class="opacity-0 -translate-y-1 scale-95"
          >
            <div
              v-if="pickerOpen"
              class="sp-popover-surface absolute right-0 top-full z-40 mt-1.5 w-[264px] rounded-[var(--sp-radius-card)] p-1.5"
            >
              <div class="px-2 py-1 text-[10.5px] font-semibold text-[var(--sp-text-muted)]">
                选择卡片插件
              </div>
              <button
                v-for="plugin in addablePlugins"
                :key="plugin.pluginId"
                type="button"
                class="flex w-full items-start gap-2.5 rounded-[var(--sp-radius-control)] px-2 py-2 text-left transition-colors cursor-pointer"
                :class="
                  plugin.available
                    ? 'hover:bg-[var(--sp-surface-subtle-hover)]'
                    : 'opacity-55 hover:bg-[var(--sp-surface-subtle)]'
                "
                @click="handlePickPlugin(plugin)"
              >
                <span
                  class="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-md"
                  :class="
                    plugin.available
                      ? 'bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)]'
                      : 'bg-[var(--sp-surface-subtle)] text-[var(--sp-text-muted)]'
                  "
                >
                  <component :is="plugin.icon" class="h-3.5 w-3.5" />
                </span>
                <span class="min-w-0 flex-1">
                  <span class="flex items-center justify-between gap-1">
                    <span class="text-xs font-medium text-[var(--sp-text-primary)]">
                      {{ plugin.name }}
                    </span>
                    <span
                      v-if="!plugin.available"
                      class="rounded px-1 py-[1px] text-[9.5px] bg-[var(--sp-surface-subtle)] text-[var(--sp-text-muted)]"
                    >
                      Phase 4
                    </span>
                  </span>
                  <span class="mt-0.5 block text-[10.5px] leading-snug text-[var(--sp-text-muted)]">
                    {{ plugin.desc }}
                  </span>
                </span>
              </button>
            </div>
          </Transition>
        </div>
      </div>

      <SpInput
        ref="searchInputRef"
        v-model="searchQuery"
        placeholder="搜索文件、应用或卡片..."
        shortcut-hint="Ctrl K"
      >
        <template #prefix>
          <Search class="h-3.5 w-3.5" />
        </template>
      </SpInput>
    </div>

    <!-- 卡片列表区域（内卡片均为 12px 圆角） -->
    <SpScrollArea>
      <div class="space-y-2.5 px-3.5 pb-3.5">
        <section
          v-for="card in filteredCards"
          :key="card.id"
          class="sp-glass-card rounded-[var(--sp-radius-card)] p-3"
          @contextmenu="openCardContextMenu($event, card.id)"
        >
          <!-- 卡片头部 -->
          <div class="flex items-center justify-between gap-2">
            <button
              type="button"
              class="flex min-w-0 items-center gap-1.5 text-left cursor-pointer"
              @click="toggleCardCollapsed(card)"
            >
              <ChevronDown
                class="h-3.5 w-3.5 shrink-0 text-[var(--sp-text-muted)] transition-transform duration-150"
                :class="card.collapsed ? '-rotate-90' : ''"
              />
              <span class="truncate text-[12.5px] font-semibold text-[var(--sp-text-primary)]">
                {{ card.title }}
              </span>
              <span
                class="shrink-0 rounded-md bg-[var(--sp-surface-subtle)] px-1.5 py-[1px] text-[10px] font-medium text-[var(--sp-text-muted)]"
              >
                {{ pluginBadgeMap[card.pluginId] ?? card.pluginId }}
              </span>
            </button>

            <!-- 精致双态视图切换胶囊 -->
            <div
              role="group"
              aria-label="切换卡片视图"
              class="flex shrink-0 items-center gap-0.5 rounded-[7px] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] p-[2px]"
            >
              <button
                type="button"
                aria-label="网格视图"
                class="flex h-5 w-5 items-center justify-center rounded-[5px] transition-all cursor-pointer"
                :class="
                  card.viewMode === 'grid'
                    ? 'bg-[var(--sp-surface-elevated)] text-[var(--sp-text-primary)] shadow-sm'
                    : 'text-[var(--sp-text-muted)] hover:text-[var(--sp-text-primary)]'
                "
                @click="setCardViewMode(card, 'grid')"
              >
                <svg width="11" height="11" viewBox="0 0 12 12" fill="none">
                  <rect x="1.2" y="1.2" width="4" height="4" rx="1" fill="currentColor" />
                  <rect x="6.8" y="1.2" width="4" height="4" rx="1" fill="currentColor" />
                  <rect x="1.2" y="6.8" width="4" height="4" rx="1" fill="currentColor" />
                  <rect x="6.8" y="6.8" width="4" height="4" rx="1" fill="currentColor" />
                </svg>
              </button>
              <button
                type="button"
                aria-label="列表视图"
                class="flex h-5 w-5 items-center justify-center rounded-[5px] transition-all cursor-pointer"
                :class="
                  card.viewMode === 'list'
                    ? 'bg-[var(--sp-surface-elevated)] text-[var(--sp-text-primary)] shadow-sm'
                    : 'text-[var(--sp-text-muted)] hover:text-[var(--sp-text-primary)]'
                "
                @click="setCardViewMode(card, 'list')"
              >
                <svg width="11" height="11" viewBox="0 0 12 12" fill="none">
                  <rect x="1.2" y="2" width="9.6" height="1.5" rx="0.75" fill="currentColor" />
                  <rect x="1.2" y="5.25" width="9.6" height="1.5" rx="0.75" fill="currentColor" />
                  <rect x="1.2" y="8.5" width="9.6" height="1.5" rx="0.75" fill="currentColor" />
                </svg>
              </button>
            </div>
          </div>

          <!-- 卡片内容 -->
          <div v-if="!card.collapsed" class="mt-2.5">
            <!-- 托管空间卡 -->
            <template v-if="card.pluginId === 'core.pocket-group'">
              <div
                v-if="card.viewMode === 'grid'"
                class="grid grid-cols-2 gap-1.5"
              >
                <div
                  v-for="slot in samplePocketSlots"
                  :key="slot.name"
                  class="flex items-center gap-2 rounded-[var(--sp-radius-control)] border border-dashed border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2.5 py-2"
                >
                  <FolderPlus class="h-4 w-4 shrink-0 text-[var(--sp-accent-text)]" />
                  <div class="min-w-0">
                    <div class="truncate text-[11.5px] font-medium text-[var(--sp-text-primary)]">
                      {{ slot.name }}
                    </div>
                    <div class="truncate text-[10px] text-[var(--sp-text-muted)]">
                      {{ slot.hint }}
                    </div>
                  </div>
                </div>
              </div>
              <div v-else class="space-y-1">
                <div
                  v-for="slot in samplePocketSlots"
                  :key="slot.name"
                  class="flex items-center justify-between rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-2.5 py-1.5"
                >
                  <span class="truncate text-xs text-[var(--sp-text-primary)]">{{ slot.name }}</span>
                  <span class="text-[10.5px] text-[var(--sp-text-muted)]">{{ slot.hint }}</span>
                </div>
              </div>
            </template>

            <!-- 文件夹映射卡 -->
            <template v-else-if="card.pluginId === 'core.folder-mirror'">
              <div
                v-if="card.viewMode === 'grid'"
                class="grid grid-cols-2 gap-1.5"
              >
                <div
                  v-for="item in sampleMirrorItems"
                  :key="item.name"
                  class="flex flex-col gap-1 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-2.5"
                >
                  <Folder class="h-4 w-4 text-[var(--sp-accent)]" />
                  <div class="truncate text-[11.5px] font-medium text-[var(--sp-text-primary)]">
                    {{ item.name }}
                  </div>
                  <div class="truncate text-[10px] text-[var(--sp-text-muted)]">
                    {{ item.time }}
                  </div>
                </div>
              </div>
              <div v-else class="space-y-1.5">
                <div
                  v-for="item in sampleMirrorItems"
                  :key="item.name"
                  class="flex items-center gap-2.5 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-2.5 py-2"
                >
                  <Folder class="h-4 w-4 shrink-0 text-[var(--sp-accent)]" />
                  <div class="min-w-0 flex-1">
                    <div class="truncate text-xs font-medium text-[var(--sp-text-primary)]">
                      {{ item.name }}
                    </div>
                    <div class="truncate text-[10px] text-[var(--sp-text-muted)]">
                      {{ item.time }}
                    </div>
                  </div>
                </div>
              </div>
            </template>

            <!-- 最近使用卡 -->
            <template v-else-if="card.pluginId === 'core.recent'">
              <div class="flex items-center gap-2.5 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-2.5 py-2.5 text-xs text-[var(--sp-text-secondary)]">
                <Clock class="h-4 w-4 shrink-0 text-[var(--sp-text-muted)]" />
                <span>暂无最近打开记录，启用文件托管后将自动记录</span>
              </div>
            </template>
          </div>
        </section>

        <div
          v-if="filteredCards.length === 0"
          class="flex flex-col items-center justify-center rounded-[var(--sp-radius-card)] border border-dashed border-[var(--sp-card-border)] py-10 text-center"
        >
          <Sparkles class="h-5 w-5 text-[var(--sp-text-muted)]" />
          <p class="mt-2 text-xs text-[var(--sp-text-secondary)]">
            {{ searchQuery ? '没有匹配的卡片' : '当前空间还没有卡片，点击上方「添加卡片」创建' }}
          </p>
        </div>
      </div>
    </SpScrollArea>

    <!-- 底部极简状态条 -->
    <footer class="flex h-8 shrink-0 items-center justify-between border-t border-[var(--sp-card-border)] px-3.5 text-[11px] text-[var(--sp-text-muted)]">
      <span class="flex items-center gap-1.5">
        <Puzzle class="h-3 w-3" />
        <span>{{ store.state.globalShortcut }} 唤出 · 自动存档</span>
      </span>
      <span>{{ store.state.dockSide === 'right' ? '右侧停靠' : '左侧停靠' }}</span>
    </footer>

    <SpContextMenu
      :visible="cardMenu.visible"
      :x="cardMenu.x"
      :y="cardMenu.y"
      :items="cardMenuItems"
      @close="cardMenu.visible = false"
      @select="onCardMenuSelect"
    />

    <!-- 自定义卡片重命名弹窗 -->
    <SpModal
      :visible="renameDialog.visible"
      title="重命名卡片"
      @close="renameDialog.visible = false"
    >
      <SpInput v-model="renameDialog.title" placeholder="输入新的卡片标题..." />
      <template #footer>
        <SpButton variant="ghost" @click="renameDialog.visible = false">取消</SpButton>
        <SpButton variant="primary" @click="submitRename">保存</SpButton>
      </template>
    </SpModal>

    <SpRecoveryModal
      :report="store.state.recovery"
      :busy="recoveryBusy"
      @restore="handleRestoreBackup"
      @dismiss="handleDismissRecovery"
    />

    <SpToastHost />
  </aside>
</template>
