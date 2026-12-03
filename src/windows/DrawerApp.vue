<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  ChevronDown,
  Clock,
  Folder,
  FolderPlus,
  LayoutGrid,
  List,
  Pin,
  PinOff,
  Plus,
  Puzzle,
  Search,
  Settings,
  Sparkles,
  Timer,
  Mic,
  X,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpContextMenu from '@/components/ui/SpContextMenu.vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpInput from '@/components/ui/SpInput.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import SpToastHost from '@/components/ui/SpToastHost.vue'
import { useToast } from '@/composables/useToast'
import { useAppStore } from '@/stores/app'
import type { ContextMenuItem } from '@/types/app'

interface PreviewCard {
  id: string
  title: string
  badge: string
  type: 'pocket' | 'mirror' | 'recent' | 'plugin-slot'
  viewMode: 'grid' | 'list'
  collapsed: boolean
  space: 'common' | 'work'
}

const store = useAppStore()
const toast = useToast()

const activeSpace = ref<'common' | 'work'>('common')
const searchQuery = ref('')
const searchInputRef = ref<InstanceType<typeof SpInput> | null>(null)

const cards = ref<PreviewCard[]>([
  {
    id: 'card-quick-apps',
    title: '常用软件与工具',
    badge: '托管空间',
    type: 'pocket',
    viewMode: 'grid',
    collapsed: false,
    space: 'common',
  },
  {
    id: 'card-downloads',
    title: '下载文件夹',
    badge: '目录映射',
    type: 'mirror',
    viewMode: 'list',
    collapsed: false,
    space: 'common',
  },
  {
    id: 'card-recent',
    title: '最近使用',
    badge: '内置插件',
    type: 'recent',
    viewMode: 'list',
    collapsed: false,
    space: 'common',
  },
  {
    id: 'card-plugin-slot',
    title: '扩展卡片槽',
    badge: '插件生态',
    type: 'plugin-slot',
    viewMode: 'grid',
    collapsed: false,
    space: 'common',
  },
  {
    id: 'card-work-projects',
    title: '工作项目空间',
    badge: '托管空间',
    type: 'pocket',
    viewMode: 'list',
    collapsed: false,
    space: 'work',
  },
])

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

const filteredCards = computed(() => {
  const q = searchQuery.value.trim().toLowerCase()
  return cards.value.filter((c) => {
    if (c.space !== activeSpace.value) return false
    if (!q) return true
    return c.title.toLowerCase().includes(q) || c.badge.toLowerCase().includes(q)
  })
})

const cardMenuItems = computed<ContextMenuItem[]>(() => {
  const card = cards.value.find((c) => c.id === cardMenu.value.cardId)
  if (!card) return []
  return [
    {
      id: 'toggle-view',
      label: card.viewMode === 'grid' ? '切换为列表视图' : '切换为网格视图',
      icon: card.viewMode === 'grid' ? List : LayoutGrid,
    },
    {
      id: 'toggle-collapse',
      label: card.collapsed ? '展开卡片' : '折叠卡片',
      icon: ChevronDown,
    },
    { id: 'div-1', label: '', divider: true },
    {
      id: 'settings',
      label: '管理卡片与插件',
      icon: Settings,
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

function onCardMenuSelect(actionId: string) {
  const card = cards.value.find((c) => c.id === cardMenu.value.cardId)
  if (!card) return
  if (actionId === 'toggle-view') {
    card.viewMode = card.viewMode === 'grid' ? 'list' : 'grid'
  } else if (actionId === 'toggle-collapse') {
    card.collapsed = !card.collapsed
  } else if (actionId === 'settings') {
    void store.openSettings()
  }
}

function togglePin() {
  const next = !store.state.drawerPinned
  void store.setDrawerPinned(next)
  toast.show(next ? '已钉住侧栏，失焦不会自动收起' : '已取消钉住')
}

function handleKeydown(e: KeyboardEvent) {
  if ((e.ctrlKey && e.key.toLowerCase() === 'k') || (e.key === '/' && document.activeElement?.tagName !== 'INPUT')) {
    e.preventDefault()
    searchInputRef.value?.focus()
    return
  }
  if (e.key === 'Escape' && !store.state.drawerPinned && !cardMenu.value.visible) {
    void store.closeDrawer()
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
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleKeydown)
  store.dispose()
})
</script>

<template>
  <div class="h-full w-full p-[1px]">
    <aside
      class="sp-glass-drawer flex h-full w-full flex-col overflow-hidden rounded-[15px] transition-transform duration-180 ease-[cubic-bezier(0.16,1,0.3,1)]"
    >
      <!-- 顶部栏 -->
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
          <SpIconButton label="收起侧栏 (Esc)" @click="store.closeDrawer()">
            <X class="h-3.5 w-3.5" />
          </SpIconButton>
        </div>
      </header>

      <!-- 空间标签 + 搜索 -->
      <div class="shrink-0 space-y-2.5 px-3.5 pb-2.5">
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-1 rounded-[9px] bg-[var(--sp-surface-subtle)] p-[3px]">
            <button
              type="button"
              class="rounded-[6px] px-2.5 py-1 text-xs font-medium transition-all cursor-pointer"
              :class="
                activeSpace === 'common'
                  ? 'bg-[var(--sp-surface-elevated)] text-[var(--sp-text-primary)] shadow-sm'
                  : 'text-[var(--sp-text-secondary)] hover:text-[var(--sp-text-primary)]'
              "
              @click="activeSpace = 'common'"
            >
              常用空间
            </button>
            <button
              type="button"
              class="rounded-[6px] px-2.5 py-1 text-xs font-medium transition-all cursor-pointer"
              :class="
                activeSpace === 'work'
                  ? 'bg-[var(--sp-surface-elevated)] text-[var(--sp-text-primary)] shadow-sm'
                  : 'text-[var(--sp-text-secondary)] hover:text-[var(--sp-text-primary)]'
              "
              @click="activeSpace = 'work'"
            >
              工作台
            </button>
          </div>

          <button
            type="button"
            class="inline-flex h-7 items-center gap-1 rounded-lg bg-[var(--sp-surface-subtle)] px-2 text-[11px] font-medium text-[var(--sp-text-secondary)] hover:bg-[var(--sp-surface-subtle-hover)] hover:text-[var(--sp-text-primary)] cursor-pointer"
            @click="toast.show('拖拽入库与新建分组卡片将在 Phase 3 完整启用')"
          >
            <Plus class="h-3 w-3" />
            <span>新卡片</span>
          </button>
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

      <!-- 卡片列表区域 -->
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
                @click="card.collapsed = !card.collapsed"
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
                  {{ card.badge }}
                </span>
              </button>

              <div class="flex items-center gap-0.5">
                <SpIconButton
                  size="sm"
                  :label="card.viewMode === 'grid' ? '切换列表视图' : '切换网格视图'"
                  @click="card.viewMode = card.viewMode === 'grid' ? 'list' : 'grid'"
                >
                  <List v-if="card.viewMode === 'grid'" class="h-3 w-3" />
                  <LayoutGrid v-else class="h-3 w-3" />
                </SpIconButton>
              </div>
            </div>

            <!-- 卡片内容 -->
            <div v-if="!card.collapsed" class="mt-2.5">
              <!-- 托管空间卡 -->
              <template v-if="card.type === 'pocket'">
                <div
                  v-if="card.viewMode === 'grid'"
                  class="grid grid-cols-2 gap-1.5"
                >
                  <div
                    v-for="slot in samplePocketSlots"
                    :key="slot.name"
                    class="flex items-center gap-2 rounded-lg border border-dashed border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2.5 py-2"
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
                    class="flex items-center justify-between rounded-lg bg-[var(--sp-surface-subtle)] px-2.5 py-1.5"
                  >
                    <span class="truncate text-xs text-[var(--sp-text-primary)]">{{ slot.name }}</span>
                    <span class="text-[10.5px] text-[var(--sp-text-muted)]">{{ slot.hint }}</span>
                  </div>
                </div>
              </template>

              <!-- 文件夹映射卡 -->
              <template v-else-if="card.type === 'mirror'">
                <div class="space-y-1.5">
                  <div
                    v-for="item in sampleMirrorItems"
                    :key="item.name"
                    class="flex items-center gap-2.5 rounded-lg bg-[var(--sp-surface-subtle)] px-2.5 py-2"
                  >
                    <Folder class="h-4 w-4 shrink-0 text-[var(--sp-accent)]" />
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-xs font-medium text-[var(--sp-text-primary)]">
                        {{ item.name }}
                      </div>
                      <div class="truncate text-[10.5px] text-[var(--sp-text-muted)]">
                        {{ item.time }}
                      </div>
                    </div>
                  </div>
                </div>
              </template>

              <!-- 最近使用卡 -->
              <template v-else-if="card.type === 'recent'">
                <div class="flex items-center gap-2.5 rounded-lg bg-[var(--sp-surface-subtle)] px-2.5 py-2.5 text-xs text-[var(--sp-text-secondary)]">
                  <Clock class="h-4 w-4 shrink-0 text-[var(--sp-text-muted)]" />
                  <span>暂无最近打开记录，启用文件托管后将自动记录</span>
                </div>
              </template>

              <!-- 插件生态预览卡 -->
              <template v-else-if="card.type === 'plugin-slot'">
                <div class="grid grid-cols-2 gap-1.5">
                  <div class="flex items-center gap-2 rounded-lg bg-[var(--sp-surface-subtle)] px-2.5 py-2">
                    <Timer class="h-4 w-4 shrink-0 text-[var(--sp-accent-text)]" />
                    <div class="min-w-0">
                      <div class="truncate text-[11.5px] font-medium text-[var(--sp-text-primary)]">
                        倒计时插件
                      </div>
                      <div class="truncate text-[10px] text-[var(--sp-text-muted)]">
                        Phase 4 示例
                      </div>
                    </div>
                  </div>
                  <div class="flex items-center gap-2 rounded-lg bg-[var(--sp-surface-subtle)] px-2.5 py-2">
                    <Mic class="h-4 w-4 shrink-0 text-[var(--sp-accent-text)]" />
                    <div class="min-w-0">
                      <div class="truncate text-[11.5px] font-medium text-[var(--sp-text-primary)]">
                        语音备忘插件
                      </div>
                      <div class="truncate text-[10px] text-[var(--sp-text-muted)]">
                        Phase 4 示例
                      </div>
                    </div>
                  </div>
                </div>
              </template>
            </div>
          </section>

          <div
            v-if="filteredCards.length === 0"
            class="flex flex-col items-center justify-center rounded-xl border border-dashed border-[var(--sp-card-border)] py-10 text-center"
          >
            <Sparkles class="h-5 w-5 text-[var(--sp-text-muted)]" />
            <p class="mt-2 text-xs text-[var(--sp-text-secondary)]">没有匹配的卡片</p>
          </div>
        </div>
      </SpScrollArea>

      <!-- 底部极简状态条 -->
      <footer class="flex h-8 shrink-0 items-center justify-between border-t border-[var(--sp-card-border)] px-3.5 text-[11px] text-[var(--sp-text-muted)]">
        <span class="flex items-center gap-1.5">
          <Puzzle class="h-3 w-3" />
          <span>Phase 1 原型已就绪</span>
        </span>
        <span>{{ store.state.dockSide === 'right' ? '右侧停靠' : '左侧停靠' }}</span>
      </footer>
    </aside>

    <SpContextMenu
      :visible="cardMenu.visible"
      :x="cardMenu.x"
      :y="cardMenu.y"
      :items="cardMenuItems"
      @close="cardMenu.visible = false"
      @select="onCardMenuSelect"
    />
    <SpToastHost />
  </div>
</template>
