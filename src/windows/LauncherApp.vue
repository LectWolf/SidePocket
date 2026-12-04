<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  Bell,
  Clock,
  Code,
  Copy,
  CornerDownLeft,
  FileText,
  Film,
  Folder,
  Globe,
  Image,
  Inbox,
  Monitor,
  Music,
  PanelRightOpen,
  Puzzle,
  Search,
  Server,
  Settings,
  Terminal,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpContextMenu from '@/components/ui/SpContextMenu.vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import { useFileIcons } from '@/composables/useFileIcons'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type {
  ContextMenuItem,
  RecentEntry,
  SearchableFile,
  StoredPluginSearchItem,
} from '@/types/app'
import { scoreSearchMatch } from '@/utils/search'

interface LauncherEntry {
  id: string
  kind: 'recent' | 'file' | 'desktop' | 'plugin'
  title: string
  subtitle: string
  tag: string
  filePath?: string
  iconUrl?: string
  keywords?: string[]
  isDir?: boolean
  icon: unknown
  run: () => Promise<void> | void
}

const store = useAppStore()
const { ensureIcons, getIcon } = useFileIcons()

const query = ref('')
const activeIndex = ref(0)
const gridNavFocused = ref(false)
const imeComposing = ref(false)
const inputEl = ref<HTMLInputElement | null>(null)
let lastCompositionEndAt = 0

function onCompositionStart() {
  imeComposing.value = true
}

function onCompositionEnd() {
  imeComposing.value = false
  lastCompositionEndAt = performance.now()
}
const gridEl = ref<HTMLElement | null>(null)
const recentItems = ref<RecentEntry[]>([])
const searchableFiles = ref<SearchableFile[]>([])
const pluginSearchItems = ref<StoredPluginSearchItem[]>([])
const failedThumbUrls = ref<Set<string>>(new Set())
const itemElMap = new Map<number, HTMLElement>()

const PLUGIN_ICON_MAP: Record<string, unknown> = {
  image: Image,
  video: Film,
  music: Music,
  text: FileText,
  file: FileText,
  copy: Copy,
  server: Server,
  globe: Globe,
  terminal: Terminal,
  bell: Bell,
  inbox: Inbox,
  code: Code,
  puzzle: Puzzle,
}

function resolvePluginSearchIcon(iconKey?: string | null) {
  if (!iconKey) return Puzzle
  return PLUGIN_ICON_MAP[iconKey] ?? Puzzle
}

function markThumbFailed(url: string) {
  const next = new Set(failedThumbUrls.value)
  next.add(url)
  failedThumbUrls.value = next
}
const desktopMenu = ref<{ visible: boolean; x: number; y: number }>({
  visible: false,
  x: 0,
  y: 0,
})

let unlistenOpened: (() => void) | null = null
let unlistenRecent: (() => void) | null = null

function setItemRef(index: number, el: unknown) {
  if (el instanceof HTMLElement) {
    itemElMap.set(index, el)
  } else {
    itemElMap.delete(index)
  }
}

const desktopMenuItems = computed<ContextMenuItem[]>(() => [
  ...store.state.monitors.map((m) => ({
    id: `mon:${m.name}`,
    label: `显示${m.label}桌面`,
    icon: Monitor,
  })),
  { id: 'div-mon', label: '', divider: true },
  { id: 'mon:all', label: '显示全部桌面', icon: Monitor },
])

function onDesktopButtonClick(e: MouseEvent) {
  if (store.state.monitors.length <= 1) {
    void store.showDesktop()
    return
  }
  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect()
  desktopMenu.value = {
    visible: true,
    x: rect.left,
    y: rect.bottom + 6,
  }
}

function onDesktopMenuSelect(actionId: string) {
  if (actionId === 'mon:all') {
    void store.showDesktop()
  } else if (actionId.startsWith('mon:')) {
    void store.showDesktop(actionId.slice('mon:'.length))
  }
}

async function refreshData() {
  const [recents, files, pluginItems] = await Promise.all([
    ipc.getRecentItems(),
    ipc.listSearchableFiles(),
    ipc.listPluginSearchItems(),
  ])
  recentItems.value = recents
  searchableFiles.value = files
  pluginSearchItems.value = pluginItems
  const iconPaths = [
    ...recents.slice(0, 30).map((r) => r.path),
    ...files.slice(0, 40).map((f) => f.path),
  ]
  void ensureIcons(iconPaths)
}

const recentEntries = computed<LauncherEntry[]>(() =>
  recentItems.value.slice(0, 30).map((item) => ({
    id: `recent-${item.path}`,
    kind: 'recent',
    title: item.name,
    subtitle: item.path,
    tag: `${item.openCount} 次`,
    filePath: item.path,
    isDir: item.isDir,
    icon: item.isDir ? Folder : Clock,
    run: async () => {
      await store.closeLauncher()
      await ipc.openFileEntry(item.path, false, true)
    },
  })),
)

const desktopSearchEntries = computed<LauncherEntry[]>(() => {
  if (store.state.monitors.length <= 1) {
    return [
      {
        id: 'sys-show-desktop',
        kind: 'desktop',
        title: '显示桌面',
        subtitle: '收起全部窗口并显示桌面',
        tag: '桌面',
        icon: Monitor,
        run: async () => {
          await store.showDesktop()
        },
      },
    ]
  }

  return [
    ...store.state.monitors.map((m) => ({
      id: `sys-show-desktop-${m.name}`,
      kind: 'desktop' as const,
      title: `显示${m.label}桌面`,
      subtitle: `仅收起${m.label}上的窗口（再次使用可还原）`,
      tag: m.label,
      icon: Monitor,
      run: async () => {
        await store.showDesktop(m.name)
      },
    })),
    {
      id: 'sys-show-desktop-all',
      kind: 'desktop',
      title: '显示全部桌面',
      subtitle: '收起所有屏幕的窗口并显示桌面',
      tag: '全部屏幕',
      icon: Monitor,
      run: async () => {
        await store.showDesktop()
      },
    },
  ]
})

const searchableAllEntries = computed<LauncherEntry[]>(() => {
  const seen = new Set<string>()
  const list: LauncherEntry[] = []

  for (const r of recentItems.value) {
    const key = r.path.toLowerCase()
    if (seen.has(key)) continue
    seen.add(key)
    list.push({
      id: `recent-${r.path}`,
      kind: 'recent',
      title: r.name,
      subtitle: r.path,
      tag: '最近',
      filePath: r.path,
      isDir: r.isDir,
      icon: r.isDir ? Folder : FileText,
      run: async () => {
        await store.closeLauncher()
        await ipc.openFileEntry(r.path, false, true)
      },
    })
  }

  for (const f of searchableFiles.value) {
    const key = f.path.toLowerCase()
    if (seen.has(key)) continue
    seen.add(key)
    list.push({
      id: `file-${f.path}`,
      kind: 'file',
      title: f.name,
      subtitle: `${f.cardTitle} · ${f.path}`,
      tag: f.cardTitle,
      filePath: f.path,
      isDir: f.isDir,
      icon: f.isDir ? Folder : FileText,
      run: async () => {
        await store.closeLauncher()
        await ipc.openFileEntry(f.path, false, true)
      },
    })
  }

  for (const item of pluginSearchItems.value) {
    list.push({
      id: `plugin-${item.cardId}-${item.id}`,
      kind: 'plugin',
      title: item.title,
      subtitle: item.subtitle || item.cardTitle,
      tag: item.tag || item.cardTitle || '扩展',
      iconUrl: item.iconUrl ?? undefined,
      keywords: item.keywords,
      icon: resolvePluginSearchIcon(item.icon),
      run: async () => {
        await store.closeLauncher()
        await ipc.executePluginSearchItem(item.cardId, item.id)
      },
    })
  }

  list.push(...desktopSearchEntries.value)
  return list
})

const visibleEntries = computed<LauncherEntry[]>(() => {
  const q = query.value.trim()
  if (!q) {
    return recentEntries.value
  }

  const scored: { entry: LauncherEntry; score: number }[] = []
  for (const entry of searchableAllEntries.value) {
    let score = scoreSearchMatch(entry.title, q, entry.subtitle)
    if (score === 0 && entry.keywords && entry.keywords.length > 0) {
      for (const kw of entry.keywords) {
        const kwScore = scoreSearchMatch(kw, q)
        if (kwScore > 0) {
          score = Math.max(score, Math.round(kwScore * 0.85))
        }
      }
    }
    if (score > 0) {
      const recentBoost = entry.kind === 'recent' ? 18 : 0
      scored.push({ entry, score: score + recentBoost })
    }
  }
  scored.sort((a, b) => b.score - a.score)
  return scored.slice(0, 42).map((s) => s.entry)
})

const activeEntry = computed(() => visibleEntries.value[activeIndex.value] ?? null)

watch(query, () => {
  activeIndex.value = 0
  void scrollActiveIntoView()
})

watch(visibleEntries, (list) => {
  if (activeIndex.value >= list.length) {
    activeIndex.value = Math.max(0, list.length - 1)
  }
  const pathsToLoad = list
    .map((e) => e.filePath)
    .filter((p): p is string => Boolean(p))
    .slice(0, 42)
  if (pathsToLoad.length > 0) {
    void ensureIcons(pathsToLoad)
  }
})

function getGridCols(): number {
  const el = gridEl.value
  if (!el) return 7
  const cols = window
    .getComputedStyle(el)
    .gridTemplateColumns.split(' ')
    .filter(Boolean).length
  return Math.max(1, cols)
}

async function scrollActiveIntoView() {
  await nextTick()
  const el = itemElMap.get(activeIndex.value)
  el?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
}

function moveSelection(dir: 'up' | 'down' | 'left' | 'right') {
  const len = visibleEntries.value.length
  if (len === 0) return

  const cols = getGridCols()
  let next = activeIndex.value
  if (dir === 'left') {
    next = (next - 1 + len) % len
  } else if (dir === 'right') {
    next = (next + 1) % len
  } else if (dir === 'down') {
    if (next + cols < len) {
      next = next + cols
    } else {
      const curRow = Math.floor(next / cols)
      const lastRow = Math.floor((len - 1) / cols)
      if (curRow < lastRow) {
        next = len - 1
      } else {
        next = next % cols
      }
    }
  } else if (dir === 'up') {
    if (next - cols >= 0) {
      next = next - cols
    } else {
      const lastRow = Math.floor((len - 1) / cols)
      next = Math.min(len - 1, lastRow * cols + (next % cols))
    }
  }

  activeIndex.value = next
  void scrollActiveIntoView()
}

function focusSearchInput() {
  gridNavFocused.value = false
  void nextTick(() => {
    inputEl.value?.focus()
  })
}

function focusSearch() {
  query.value = ''
  activeIndex.value = 0
  gridNavFocused.value = false
  desktopMenu.value.visible = false
  void refreshData()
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
  const inInput = document.activeElement === inputEl.value
  const lowerKey = e.key.toLowerCase()

  if ((e.ctrlKey && lowerKey === 'k') || (!inInput && e.key === '/')) {
    e.preventDefault()
    focusSearchInput()
    return
  }

  if (e.key === 'Tab') {
    e.preventDefault()
    if (inInput) {
      inputEl.value?.blur()
      gridNavFocused.value = true
    } else {
      focusSearchInput()
    }
    return
  }

  if (e.key === 'ArrowDown') {
    e.preventDefault()
    moveSelection('down')
    return
  }
  if (e.key === 'ArrowUp') {
    e.preventDefault()
    moveSelection('up')
    return
  }
  if (e.key === 'ArrowLeft' && (!inInput || query.value.length === 0)) {
    e.preventDefault()
    moveSelection('left')
    return
  }
  if (e.key === 'ArrowRight' && (!inInput || query.value.length === 0)) {
    e.preventDefault()
    moveSelection('right')
    return
  }

  const isBareWasd = !inInput && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey
  const isAltWasd = e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey
  if (isBareWasd || isAltWasd) {
    if (lowerKey === 'w') {
      e.preventDefault()
      moveSelection('up')
      return
    }
    if (lowerKey === 's') {
      e.preventDefault()
      moveSelection('down')
      return
    }
    if (lowerKey === 'a') {
      e.preventDefault()
      moveSelection('left')
      return
    }
    if (lowerKey === 'd') {
      e.preventDefault()
      moveSelection('right')
      return
    }
  }

  const isComposingNow =
    e.isComposing ||
    e.keyCode === 229 ||
    imeComposing.value ||
    performance.now() - lastCompositionEndAt < 80

  if (e.key === 'Enter') {
    if (isComposingNow) return
    e.preventDefault()
    void runActive()
  } else if (
    e.key === ' ' &&
    !isComposingNow &&
    !e.shiftKey &&
    !e.ctrlKey &&
    !e.altKey &&
    !e.metaKey &&
    visibleEntries.value.length > 0
  ) {
    e.preventDefault()
    void runActive()
  } else if (e.key === 'Escape') {
    e.preventDefault()
    if (desktopMenu.value.visible) {
      desktopMenu.value.visible = false
      return
    }
    if (query.value) {
      query.value = ''
      activeIndex.value = 0
      focusSearchInput()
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
  unlistenRecent = await ipc.onRecentChanged(() => {
    void refreshData()
  })
  window.addEventListener('keydown', handleKeydown)
  focusSearch()
})

onBeforeUnmount(() => {
  unlistenOpened?.()
  unlistenRecent?.()
  window.removeEventListener('keydown', handleKeydown)
  store.dispose()
})
</script>

<template>
  <div class="flex h-full w-full flex-col overflow-hidden bg-[var(--sp-drawer-bg)]">
    <!-- 顶部搜索框 + 显示桌面 / 侧栏 / 设置 -->
    <header class="flex h-[54px] shrink-0 items-center gap-3 border-b border-[var(--sp-card-border)] px-4">
      <Search class="h-[18px] w-[18px] shrink-0 text-[var(--sp-accent)]" />
      <input
        ref="inputEl"
        v-model="query"
        type="text"
        placeholder="搜索文件、应用或扩展内容..."
        class="w-full min-w-0 bg-transparent text-[15px] font-normal text-[var(--sp-text-primary)] outline-none select-text"
        @focus="gridNavFocused = false"
        @compositionstart="onCompositionStart"
        @compositionend="onCompositionEnd"
      />
      <div class="flex shrink-0 items-center gap-1">
        <SpIconButton label="显示桌面" @click="onDesktopButtonClick($event)">
          <Monitor class="h-3.5 w-3.5" />
        </SpIconButton>
        <SpIconButton label="展开侧栏" @click="store.closeLauncher().then(() => store.openDrawer(false))">
          <PanelRightOpen class="h-3.5 w-3.5" />
        </SpIconButton>
        <SpIconButton label="打开设置" @click="store.closeLauncher().then(() => store.openSettings())">
          <Settings class="h-3.5 w-3.5" />
        </SpIconButton>
      </div>
    </header>

    <!-- 自适应列数网格（空输入展示最近使用，有输入展示搜索结果，键盘上下左右跟随滚动） -->
    <SpScrollArea>
      <div class="space-y-2.5 p-3">
        <div class="flex items-center justify-between px-1">
          <span class="text-[11px] font-semibold tracking-wide text-[var(--sp-text-muted)]">
            {{ query.trim() ? `搜索结果（${visibleEntries.length}）` : '最近使用' }}
          </span>
          <span
            v-if="gridNavFocused"
            class="rounded bg-[var(--sp-accent-soft)] px-1.5 py-[1px] text-[10px] font-medium text-[var(--sp-accent-text)]"
          >
            WASD 选择中 · 按 / 搜索
          </span>
        </div>

        <div
          v-if="visibleEntries.length > 0"
          ref="gridEl"
          class="grid gap-1.5"
          style="grid-template-columns: repeat(auto-fill, minmax(72px, 1fr))"
        >
          <button
            v-for="(entry, idx) in visibleEntries"
            :key="entry.id"
            :ref="(el) => setItemRef(idx, el)"
            type="button"
            class="group relative flex flex-col items-center gap-1 rounded-[10px] border px-1 py-2 text-center transition-colors duration-100 cursor-pointer"
            :class="
              idx === activeIndex
                ? 'border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] shadow-sm'
                : 'border-transparent hover:bg-[var(--sp-surface-subtle)]'
            "
            @mouseenter="activeIndex = idx"
            @click="entry.run()"
          >
            <div class="flex h-9 w-9 items-center justify-center rounded-xl overflow-hidden">
              <img
                v-if="entry.filePath && getIcon(entry.filePath)"
                :src="getIcon(entry.filePath)"
                alt=""
                class="h-8 w-8 object-contain transition-transform duration-150 group-hover:scale-105"
                draggable="false"
              />
              <img
                v-else-if="entry.iconUrl && !failedThumbUrls.has(entry.iconUrl)"
                :src="entry.iconUrl"
                alt=""
                class="h-8 w-8 rounded-lg object-cover transition-transform duration-150 group-hover:scale-105"
                draggable="false"
                @error="markThumbFailed(entry.iconUrl)"
              />
              <component
                :is="entry.icon"
                v-else
                class="h-6 w-6"
                :class="
                  entry.kind === 'desktop' || entry.isDir
                    ? 'text-[var(--sp-accent)]'
                    : entry.kind === 'plugin'
                      ? 'text-[var(--sp-accent-text)]'
                      : 'text-[var(--sp-text-secondary)]'
                "
              />
            </div>
            <div class="w-full space-y-0.5">
              <div class="line-clamp-2 min-h-[26px] w-full [overflow-wrap:anywhere] text-[10.5px] font-medium leading-[1.24] text-[var(--sp-text-primary)]">
                {{ entry.title }}
              </div>
              <div class="truncate text-[9px] text-[var(--sp-text-muted)]">
                {{ entry.tag }}
              </div>
            </div>
            <CornerDownLeft
              v-if="idx === activeIndex"
              class="absolute right-1.5 top-1.5 h-3 w-3 text-[var(--sp-accent-text)] opacity-85"
            />
          </button>
        </div>

        <div
          v-else
          class="flex flex-col items-center justify-center py-14 text-center"
        >
          <SidePocketMark :size="28" />
          <p class="mt-2.5 text-xs text-[var(--sp-text-secondary)]">
            {{ query.trim() ? '没有找到相关结果' : '暂无最近使用记录，可以直接搜索文件或应用' }}
          </p>
        </div>
      </div>
    </SpScrollArea>

    <!-- 底部提示条 -->
    <footer class="flex h-8 shrink-0 items-center justify-between gap-3 border-t border-[var(--sp-card-border)] px-4 text-[11px] text-[var(--sp-text-muted)]">
      <div class="min-w-0 truncate">
        {{ activeEntry ? activeEntry.subtitle : '输入名称或拼音即可搜索' }}
      </div>
      <div class="flex shrink-0 items-center gap-1.5">
        <span>方向键 / Tab+WASD</span>
        <span>·</span>
        <span>回车 / 空格打开</span>
      </div>
    </footer>

    <!-- 多屏独立显示桌面选择菜单 -->
    <SpContextMenu
      :visible="desktopMenu.visible"
      :x="desktopMenu.x"
      :y="desktopMenu.y"
      :items="desktopMenuItems"
      @close="desktopMenu.visible = false"
      @select="onDesktopMenuSelect"
    />
  </div>
</template>
