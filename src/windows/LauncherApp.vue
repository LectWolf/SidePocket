<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  Clock,
  CornerDownLeft,
  FileText,
  Folder,
  Monitor,
  PanelRightOpen,
  Search,
  Settings,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import { useFileIcons } from '@/composables/useFileIcons'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type { RecentEntry, SearchableFile } from '@/types/app'
import { scoreSearchMatch } from '@/utils/search'

interface LauncherEntry {
  id: string
  kind: 'recent' | 'file' | 'desktop'
  title: string
  subtitle: string
  tag: string
  filePath?: string
  isDir?: boolean
  icon: unknown
  run: () => Promise<void> | void
}

const GRID_COLS = 5

const store = useAppStore()
const { ensureIcons, getIcon } = useFileIcons()

const query = ref('')
const activeIndex = ref(0)
const gridNavFocused = ref(false)
const inputEl = ref<HTMLInputElement | null>(null)
const recentItems = ref<RecentEntry[]>([])
const searchableFiles = ref<SearchableFile[]>([])
const itemElMap = new Map<number, HTMLElement>()

let unlistenOpened: (() => void) | null = null
let unlistenRecent: (() => void) | null = null

function setItemRef(index: number, el: unknown) {
  if (el instanceof HTMLElement) {
    itemElMap.set(index, el)
  } else {
    itemElMap.delete(index)
  }
}

async function refreshData() {
  const [recents, files] = await Promise.all([
    ipc.getRecentItems(),
    ipc.listSearchableFiles(),
  ])
  recentItems.value = recents
  searchableFiles.value = files
  const iconPaths = [
    ...recents.slice(0, 25).map((r) => r.path),
    ...files.slice(0, 35).map((f) => f.path),
  ]
  void ensureIcons(iconPaths)
}

const recentEntries = computed<LauncherEntry[]>(() =>
  recentItems.value.slice(0, 25).map((item) => ({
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

const showDesktopEntry: LauncherEntry = {
  id: 'sys-show-desktop',
  kind: 'desktop',
  title: '显示桌面',
  subtitle: '切换显示 Windows 桌面（相当于 Win + D）',
  tag: '桌面',
  icon: Monitor,
  run: async () => {
    await store.showDesktop()
  },
}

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

  list.push(showDesktopEntry)
  return list
})

const visibleEntries = computed<LauncherEntry[]>(() => {
  const q = query.value.trim()
  if (!q) {
    return recentEntries.value
  }

  const scored: { entry: LauncherEntry; score: number }[] = []
  for (const entry of searchableAllEntries.value) {
    const score = scoreSearchMatch(entry.title, q, entry.subtitle)
    if (score > 0) {
      // 最近使用略微加权，同时目录与精确命中仍占主导
      const recentBoost = entry.kind === 'recent' ? 18 : 0
      scored.push({ entry, score: score + recentBoost })
    }
  }
  scored.sort((a, b) => b.score - a.score)
  return scored.slice(0, 35).map((s) => s.entry)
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
    .slice(0, 35)
  if (pathsToLoad.length > 0) {
    void ensureIcons(pathsToLoad)
  }
})

async function scrollActiveIntoView() {
  await nextTick()
  const el = itemElMap.get(activeIndex.value)
  el?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
}

function moveSelection(dir: 'up' | 'down' | 'left' | 'right') {
  const len = visibleEntries.value.length
  if (len === 0) return

  let next = activeIndex.value
  if (dir === 'left') {
    next = (next - 1 + len) % len
  } else if (dir === 'right') {
    next = (next + 1) % len
  } else if (dir === 'down') {
    if (next + GRID_COLS < len) {
      next = next + GRID_COLS
    } else {
      const curRow = Math.floor(next / GRID_COLS)
      const lastRow = Math.floor((len - 1) / GRID_COLS)
      if (curRow < lastRow) {
        next = len - 1
      } else {
        next = next % GRID_COLS
      }
    }
  } else if (dir === 'up') {
    if (next - GRID_COLS >= 0) {
      next = next - GRID_COLS
    } else {
      const lastRow = Math.floor((len - 1) / GRID_COLS)
      next = Math.min(len - 1, lastRow * GRID_COLS + (next % GRID_COLS))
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

  // 支持 Alt+WASD 在输入时随时移动，或 Tab 切到网格后直接用 WASD 选择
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

  if (e.key === 'Enter') {
    e.preventDefault()
    void runActive()
  } else if (e.key === 'Escape') {
    e.preventDefault()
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
    <!-- 顶部居中大搜索框 + 显示桌面 / 侧栏 / 设置 -->
    <header class="flex h-[54px] shrink-0 items-center gap-3 border-b border-[var(--sp-card-border)] px-4">
      <Search class="h-[18px] w-[18px] shrink-0 text-[var(--sp-accent)]" />
      <input
        ref="inputEl"
        v-model="query"
        type="text"
        placeholder="搜索文件、目录映射、拼音、模糊拼写..."
        class="w-full min-w-0 bg-transparent text-[15px] font-normal text-[var(--sp-text-primary)] outline-none select-text"
        @focus="gridNavFocused = false"
      />
      <div class="flex shrink-0 items-center gap-1">
        <SpIconButton label="显示桌面" @click="store.showDesktop()">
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

    <!-- 5 列网格区（空输入展示最近使用，有输入展示目录映射/空间文件综合搜索，支持跟随滚动） -->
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
            WASD 网格导航中（按 / 继续搜索）
          </span>
        </div>

        <div v-if="visibleEntries.length > 0" class="grid grid-cols-5 gap-2">
          <button
            v-for="(entry, idx) in visibleEntries"
            :key="entry.id"
            :ref="(el) => setItemRef(idx, el)"
            type="button"
            class="group relative flex flex-col items-center gap-1.5 rounded-[10px] border px-1.5 py-2.5 text-center transition-colors duration-100 cursor-pointer"
            :class="
              idx === activeIndex
                ? 'border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] shadow-sm'
                : 'border-transparent hover:bg-[var(--sp-surface-subtle)]'
            "
            @mouseenter="activeIndex = idx"
            @click="entry.run()"
          >
            <div class="flex h-10 w-10 items-center justify-center rounded-xl">
              <img
                v-if="entry.filePath && getIcon(entry.filePath)"
                :src="getIcon(entry.filePath)"
                alt=""
                class="h-9 w-9 object-contain transition-transform duration-150 group-hover:scale-105"
                draggable="false"
              />
              <component
                :is="entry.icon"
                v-else
                class="h-7 w-7"
                :class="
                  entry.kind === 'desktop' || entry.isDir
                    ? 'text-[var(--sp-accent)]'
                    : 'text-[var(--sp-text-secondary)]'
                "
              />
            </div>
            <div class="w-full space-y-0.5">
              <div class="line-clamp-2 min-h-[28px] w-full [overflow-wrap:anywhere] text-[11px] font-medium leading-[1.28] text-[var(--sp-text-primary)]">
                {{ entry.title }}
              </div>
              <div class="truncate text-[9.5px] text-[var(--sp-text-muted)]">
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
            {{ query.trim() ? '未找到匹配的文件或目录' : '暂无最近使用记录，可搜索空间与目录映射内容或点击右上角显示桌面' }}
          </p>
        </div>
      </div>
    </SpScrollArea>

    <!-- 底部选中路径与操作按键提示 -->
    <footer class="flex h-8 shrink-0 items-center justify-between gap-3 border-t border-[var(--sp-card-border)] px-4 text-[11px] text-[var(--sp-text-muted)]">
      <div class="min-w-0 truncate">
        {{ activeEntry ? activeEntry.subtitle : '支持全拼/首字母/模糊纠错检索' }}
      </div>
      <div class="flex shrink-0 items-center gap-1.5">
        <span>↑↓←→ / Tab+WASD</span>
        <span>·</span>
        <span>↵ 打开</span>
        <span>·</span>
        <span>Esc 关闭</span>
      </div>
    </footer>
  </div>
</template>
