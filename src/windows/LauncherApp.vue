<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  Archive,
  Clock,
  CornerDownLeft,
  Folder,
  FolderOpen,
  LayoutGrid,
  Moon,
  PanelRightOpen,
  Search,
  Settings,
  Sun,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'

interface LauncherEntry {
  id: string
  group: 'recent' | 'card' | 'action'
  title: string
  subtitle: string
  badge: string
  icon: unknown
  run: () => Promise<void> | void
}

const store = useAppStore()
const query = ref('')
const activeIndex = ref(0)
const inputEl = ref<HTMLInputElement | null>(null)
let unlistenOpened: (() => void) | null = null

const spaceNameMap = computed(() => {
  const m = new Map<string, string>()
  for (const s of store.state.workspace.spaces) {
    m.set(s.id, s.name)
  }
  return m
})

const cardPluginLabel: Record<string, string> = {
  'core.pocket-group': '托管空间',
  'core.folder-mirror': '目录映射',
  'core.recent': '最近使用',
}

const recentEntries = computed<LauncherEntry[]>(() => [
  {
    id: 'recent-downloads',
    group: 'recent',
    title: '下载文件夹',
    subtitle: '前往侧栏「常用空间」浏览下载内容（Phase 3 接入最近打开记录）',
    badge: '最近',
    icon: FolderOpen,
    run: async () => {
      await store.setActiveSpace('common')
      await store.closeLauncher()
      await store.openDrawer(false)
    },
  },
  {
    id: 'recent-quick-apps',
    group: 'recent',
    title: '常用软件与工具',
    subtitle: '打开托管收纳分组',
    badge: '最近',
    icon: Clock,
    run: async () => {
      await store.setActiveSpace('common')
      await store.closeLauncher()
      await store.openDrawer(false)
    },
  },
])

const cardEntries = computed<LauncherEntry[]>(() =>
  store.state.workspace.cards.map((card) => ({
    id: `card-${card.id}`,
    group: 'card',
    title: card.title,
    subtitle: `${spaceNameMap.value.get(card.spaceId) ?? '空间'} · ${cardPluginLabel[card.pluginId] ?? card.pluginId}`,
    badge: '卡片',
    icon: card.pluginId === 'core.folder-mirror' ? Folder : LayoutGrid,
    run: async () => {
      await store.setActiveSpace(card.spaceId)
      await store.closeLauncher()
      await store.openDrawer(false)
    },
  })),
)

const quickActionEntries = computed<LauncherEntry[]>(() => [
  {
    id: 'act-drawer',
    group: 'action',
    title: '展开 SidePocket 侧栏',
    subtitle: '在当前停靠屏幕边缘打开侧栏抽屉',
    badge: '指令',
    icon: PanelRightOpen,
    run: async () => {
      await store.closeLauncher()
      await store.openDrawer(false)
    },
  },
  {
    id: 'act-settings',
    group: 'action',
    title: '打开 SidePocket 设置',
    subtitle: '配置快捷键、多屏停靠、显示避让与存档管理',
    badge: '指令',
    icon: Settings,
    run: async () => {
      await store.closeLauncher()
      await store.openSettings()
    },
  },
  {
    id: 'act-theme',
    group: 'action',
    title: store.state.effectiveTheme === 'dark' ? '切换为浅色主题' : '切换为深色主题',
    subtitle: '立即同步所有窗口与毛玻璃外观',
    badge: '外观',
    icon: store.state.effectiveTheme === 'dark' ? Sun : Moon,
    run: async () => {
      await store.setThemeMode(store.state.effectiveTheme === 'dark' ? 'light' : 'dark')
    },
  },
  {
    id: 'act-backup',
    group: 'action',
    title: '立即创建 SHA-256 存档快照',
    subtitle: '备份当前全部配置与卡片布局',
    badge: '存档',
    icon: Archive,
    run: async () => {
      await ipc.createBackup()
      await store.closeLauncher()
    },
  },
])

const visibleEntries = computed(() => {
  const q = query.value.trim().toLowerCase()
  const all = [
    ...recentEntries.value,
    ...cardEntries.value,
    ...quickActionEntries.value,
  ]
  if (!q) {
    return all
  }
  return all.filter(
    (item) =>
      item.title.toLowerCase().includes(q) ||
      item.subtitle.toLowerCase().includes(q) ||
      item.badge.toLowerCase().includes(q),
  )
})

const groupedSections = computed(() => {
  const sections: { key: string; title: string; items: { entry: LauncherEntry; flatIndex: number }[] }[] = []
  const defs: { key: LauncherEntry['group']; title: string }[] = [
    { key: 'recent', title: '最近使用' },
    { key: 'card', title: '空间卡片直达' },
    { key: 'action', title: '快捷指令' },
  ]
  let idx = 0
  for (const def of defs) {
    const matched = visibleEntries.value.filter((e) => e.group === def.key)
    if (matched.length > 0) {
      sections.push({
        key: def.key,
        title: def.title,
        items: matched.map((entry) => ({ entry, flatIndex: idx++ })),
      })
    }
  }
  return sections
})

watch(visibleEntries, (list) => {
  if (activeIndex.value >= list.length) {
    activeIndex.value = Math.max(0, list.length - 1)
  }
})

function focusSearch() {
  query.value = ''
  activeIndex.value = 0
  void nextTick(() => {
    inputEl.value?.focus()
  })
}

async function runActive() {
  const target = visibleEntries.value[activeIndex.value]
  if (target) {
    await target.run()
  }
}

function handleKeydown(e: KeyboardEvent) {
  const len = visibleEntries.value.length
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    if (len > 0) activeIndex.value = (activeIndex.value + 1) % len
  } else if (e.key === 'ArrowUp') {
    e.preventDefault()
    if (len > 0) activeIndex.value = (activeIndex.value - 1 + len) % len
  } else if (e.key === 'Enter') {
    e.preventDefault()
    void runActive()
  } else if (e.key === 'Escape') {
    e.preventDefault()
    if (query.value) {
      query.value = ''
      activeIndex.value = 0
    } else {
      void store.closeLauncher()
    }
  }
}

onMounted(async () => {
  await store.init()
  unlistenOpened = await ipc.onLauncherOpened(() => {
    focusSearch()
  })
  window.addEventListener('keydown', handleKeydown)
  focusSearch()
})

onBeforeUnmount(() => {
  unlistenOpened?.()
  window.removeEventListener('keydown', handleKeydown)
  store.dispose()
})
</script>

<template>
  <div class="flex h-full w-full flex-col overflow-hidden bg-[var(--sp-drawer-bg)]">
    <!-- 顶部居中大搜索框 -->
    <header class="flex h-[56px] shrink-0 items-center gap-3 border-b border-[var(--sp-card-border)] px-4">
      <Search class="h-[18px] w-[18px] shrink-0 text-[var(--sp-accent)]" />
      <input
        ref="inputEl"
        v-model="query"
        type="text"
        placeholder="搜索最近使用、空间卡片或输入指令..."
        class="w-full min-w-0 bg-transparent text-[15px] font-normal text-[var(--sp-text-primary)] outline-none select-text"
      />
      <div class="flex shrink-0 items-center gap-1">
        <SpIconButton label="展开侧栏" @click="store.closeLauncher().then(() => store.openDrawer(false))">
          <PanelRightOpen class="h-3.5 w-3.5" />
        </SpIconButton>
        <SpIconButton label="打开设置" @click="store.closeLauncher().then(() => store.openSettings())">
          <Settings class="h-3.5 w-3.5" />
        </SpIconButton>
      </div>
    </header>

    <!-- 下方最近使用 + 空间直达 + 快捷指令列表 -->
    <SpScrollArea>
      <div class="space-y-3 p-3">
        <div v-for="sec in groupedSections" :key="sec.key" class="space-y-1">
          <div class="px-2 text-[11px] font-semibold tracking-wide text-[var(--sp-text-muted)]">
            {{ sec.title }}
          </div>
          <button
            v-for="{ entry, flatIndex } in sec.items"
            :key="entry.id"
            type="button"
            class="flex w-full items-center justify-between gap-3 rounded-[10px] px-2.5 py-2 text-left transition-colors cursor-pointer"
            :class="
              flatIndex === activeIndex
                ? 'bg-[var(--sp-accent-soft)] text-[var(--sp-text-primary)]'
                : 'hover:bg-[var(--sp-surface-subtle)]'
            "
            @mouseenter="activeIndex = flatIndex"
            @click="entry.run()"
          >
            <div class="flex min-w-0 items-center gap-2.5">
              <span
                class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg"
                :class="
                  flatIndex === activeIndex
                    ? 'bg-[var(--sp-accent)] text-white'
                    : 'bg-[var(--sp-surface-subtle)] text-[var(--sp-accent-text)]'
                "
              >
                <component :is="entry.icon" class="h-3.5 w-3.5" />
              </span>
              <div class="min-w-0">
                <div class="truncate text-[13px] font-medium text-[var(--sp-text-primary)]">
                  {{ entry.title }}
                </div>
                <div class="truncate text-[11px] text-[var(--sp-text-muted)]">
                  {{ entry.subtitle }}
                </div>
              </div>
            </div>

            <div class="flex shrink-0 items-center gap-2">
              <span class="rounded-md bg-[var(--sp-surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--sp-text-muted)]">
                {{ entry.badge }}
              </span>
              <CornerDownLeft
                v-if="flatIndex === activeIndex"
                class="h-3.5 w-3.5 text-[var(--sp-accent-text)]"
              />
            </div>
          </button>
        </div>

        <div
          v-if="groupedSections.length === 0"
          class="flex flex-col items-center justify-center py-12 text-center"
        >
          <SidePocketMark :size="28" />
          <p class="mt-2.5 text-xs text-[var(--sp-text-secondary)]">
            未找到匹配的结果
          </p>
        </div>
      </div>
    </SpScrollArea>

    <!-- 底部提示条 -->
    <footer class="flex h-8 shrink-0 items-center justify-between border-t border-[var(--sp-card-border)] px-4 text-[11px] text-[var(--sp-text-muted)]">
      <div class="flex items-center gap-2">
        <SidePocketMark :size="14" />
        <span>SidePocket 快捷搜索</span>
      </div>
      <span>↑↓ 选择 · ↵ 打开 · Esc 关闭</span>
    </footer>
  </div>
</template>
