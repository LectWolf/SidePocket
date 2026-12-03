<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { FileText, Folder } from 'lucide-vue-next'
import type { FileEntry } from '@/types/app'

const props = withDefaults(
  defineProps<{
    cardId?: string
    entries: FileEntry[]
    viewMode: 'grid' | 'list'
    getIcon: (path: string) => string | undefined
    allowReorder?: boolean
    allowDragOut?: boolean
    openMode?: 'single' | 'double'
    externalDraggingPath?: string | null
  }>(),
  {
    cardId: '',
    allowReorder: true,
    allowDragOut: true,
    openMode: 'double',
    externalDraggingPath: null,
  },
)

const emit = defineEmits<{
  open: [entry: FileEntry, event: MouseEvent]
  contextmenu: [entry: FileEntry, event: MouseEvent]
  reorder: [orderedFileNames: string[]]
  'dragging-change': [dragging: boolean]
  'file-drag-start': [
    payload: {
      cardId: string
      entry: FileEntry
      viewMode: 'grid' | 'list'
      clientX: number
      clientY: number
      offsetX: number
      offsetY: number
      width: number
      height: number
    },
  ]
}>()

// 悬浮完整文件名气泡（按真实宽度居中并贴边防裁切）
const tooltipEl = ref<HTMLElement | null>(null)
const hoverTooltip = ref<{
  visible: boolean
  name: string
  meta: string
  x: number
  y: number
  below: boolean
}>({
  visible: false,
  name: '',
  meta: '',
  x: 0,
  y: 0,
  below: false,
})
let tooltipTimer: number | undefined

// 卡片内文件拖动排序与拖出状态
const listContainerEl = ref<HTMLElement | null>(null)
const selectedPath = ref<string | null>(null)
const draggingPath = ref<string | null>(null)
const previewPaths = ref<string[] | null>(null)
const ghostBox = ref<{
  entry: FileEntry
  x: number
  y: number
  width: number
  height: number
} | null>(null)

const itemElMap = new Map<string, HTMLElement>()
let armTimer: number | undefined
let pendingClearPreviewTimer: number | undefined
let pendingEntry: FileEntry | null = null
let lastClickPath: string | null = null
let lastClickAt = 0
let downX = 0
let downY = 0
let offsetX = 0
let offsetY = 0
let didMove = false

function setItemRef(path: string, el: unknown) {
  if (el instanceof HTMLElement) {
    itemElMap.set(path, el)
  } else {
    itemElMap.delete(path)
  }
}

const displayEntries = computed(() => {
  if (!previewPaths.value) return props.entries
  const map = new Map(props.entries.map((e) => [e.path, e]))
  const ordered = previewPaths.value
    .map((p) => map.get(p))
    .filter((e): e is FileEntry => Boolean(e))
  for (const e of props.entries) {
    if (!ordered.some((o) => o.path === e.path)) ordered.push(e)
  }
  return ordered
})

watch(
  () => props.entries,
  () => {
    selectedPath.value = null
    lastClickPath = null
    if (!draggingPath.value) {
      window.clearTimeout(pendingClearPreviewTimer)
      previewPaths.value = null
    }
  },
)

watch(
  () => props.externalDraggingPath,
  (next) => {
    if (!next && draggingPath.value) {
      window.clearTimeout(armTimer)
      pendingEntry = null
      draggingPath.value = null
      ghostBox.value = null
      previewPaths.value = null
    }
  },
)

function isPointerInsideList(clientX: number, clientY: number, pad = 14): boolean {
  const el = listContainerEl.value
  if (!el) return true
  const r = el.getBoundingClientRect()
  return (
    clientX >= r.left - pad &&
    clientX <= r.right + pad &&
    clientY >= r.top - pad &&
    clientY <= r.bottom + pad
  )
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`
}

function formatDate(ms: number): string {
  if (!ms) return ''
  const d = new Date(ms)
  const m = String(d.getMonth() + 1).padStart(2, '0')
  const day = String(d.getDate()).padStart(2, '0')
  const h = String(d.getHours()).padStart(2, '0')
  const min = String(d.getMinutes()).padStart(2, '0')
  return `${m}/${day} ${h}:${min}`
}

function onItemMouseEnter(entry: FileEntry, e: MouseEvent) {
  if (draggingPath.value) return
  const target = e.currentTarget as HTMLElement
  window.clearTimeout(tooltipTimer)
  tooltipTimer = window.setTimeout(async () => {
    if (draggingPath.value) return
    const rect = target.getBoundingClientRect()
    const below = rect.top < 72
    const y = below ? rect.bottom + 6 : rect.top - 6
    const meta = entry.isDir
      ? `文件夹${entry.modifiedMs ? ' · ' + formatDate(entry.modifiedMs) : ''}`
      : `${formatSize(entry.sizeBytes)}${entry.modifiedMs ? ' · ' + formatDate(entry.modifiedMs) : ''}`

    hoverTooltip.value = {
      visible: true,
      name: entry.name,
      meta,
      x: rect.left,
      y,
      below,
    }

    await nextTick()
    const tipW = tooltipEl.value?.getBoundingClientRect().width ?? 140
    const centeredX = rect.left + rect.width / 2 - tipW / 2
    const maxX = Math.max(8, window.innerWidth - tipW - 8)
    hoverTooltip.value = {
      ...hoverTooltip.value,
      x: Math.min(Math.max(8, centeredX), maxX),
    }
  }, 300)
}

function hideHoverTooltip() {
  window.clearTimeout(tooltipTimer)
  hoverTooltip.value.visible = false
}

function activateDrag(entry: FileEntry, clientX: number, clientY: number) {
  const el = itemElMap.get(entry.path)
  if (!el) return
  const rect = el.getBoundingClientRect()
  offsetX = clientX - rect.left
  offsetY = clientY - rect.top
  draggingPath.value = entry.path
  selectedPath.value = null
  lastClickPath = null
  previewPaths.value = props.entries.map((e) => e.path)
  if (props.cardId) {
    ghostBox.value = null
    emit('file-drag-start', {
      cardId: props.cardId,
      entry,
      viewMode: props.viewMode,
      clientX,
      clientY,
      offsetX,
      offsetY,
      width: rect.width,
      height: rect.height,
    })
  } else {
    ghostBox.value = {
      entry,
      x: clientX - offsetX,
      y: clientY - offsetY,
      width: rect.width,
      height: rect.height,
    }
  }
  hideHoverTooltip()
  emit('dragging-change', true)
}

function onItemPointerDown(entry: FileEntry, e: PointerEvent) {
  hideHoverTooltip()
  if (e.button !== 0) return
  pendingEntry = entry
  downX = e.clientX
  downY = e.clientY
  didMove = false

  const canReorder = props.allowReorder && props.entries.length >= 2
  if (!canReorder && !props.allowDragOut) return
  window.clearTimeout(armTimer)
  armTimer = window.setTimeout(() => {
    if (pendingEntry && pendingEntry.path === entry.path) {
      activateDrag(entry, downX, downY)
    }
  }, 180)
}

function onWindowPointerMove(e: PointerEvent) {
  if (!pendingEntry && !draggingPath.value) return

  if (!draggingPath.value && pendingEntry) {
    const dist = Math.hypot(e.clientX - downX, e.clientY - downY)
    if (dist > 6) {
      window.clearTimeout(armTimer)
      const canReorder = props.allowReorder && props.entries.length >= 2
      if (canReorder || props.allowDragOut) {
        activateDrag(pendingEntry, e.clientX, e.clientY)
      }
    }
    return
  }

  const activePath = draggingPath.value
  if (!activePath) return
  didMove = true

  if (!props.cardId && ghostBox.value) {
    ghostBox.value = {
      ...ghostBox.value,
      x: e.clientX - offsetX,
      y: e.clientY - offsetY,
    }
  }

  const canReorder = props.allowReorder && props.entries.length >= 2
  if (!canReorder) return

  if (!isPointerInsideList(e.clientX, e.clientY)) {
    if (previewPaths.value) {
      previewPaths.value = null
    }
    return
  }

  if (!previewPaths.value) {
    previewPaths.value = props.entries.map((item) => item.path)
  }
  const current = previewPaths.value
  if (!current) return

  let bestTargetPath: string | null = null
  let insertAfter = false

  if (props.viewMode === 'grid') {
    let minDist = Infinity
    for (const p of current) {
      if (p === activePath) continue
      const el = itemElMap.get(p)
      if (!el) continue
      const rect = el.getBoundingClientRect()
      const cx = rect.left + rect.width / 2
      const cy = rect.top + rect.height / 2
      const d = Math.hypot(e.clientX - cx, e.clientY - cy)
      if (d < minDist) {
        minDist = d
        bestTargetPath = p
        insertAfter = e.clientX > cx
      }
    }
  } else {
    for (const p of current) {
      if (p === activePath) continue
      const el = itemElMap.get(p)
      if (!el) continue
      const rect = el.getBoundingClientRect()
      if (e.clientY < rect.top + rect.height / 2) {
        bestTargetPath = p
        insertAfter = false
        break
      }
    }
  }

  const withoutActive = current.filter((p) => p !== activePath)
  let insertIdx = withoutActive.length
  if (bestTargetPath) {
    const idx = withoutActive.indexOf(bestTargetPath)
    if (idx !== -1) {
      insertIdx = insertAfter ? idx + 1 : idx
    }
  }
  withoutActive.splice(insertIdx, 0, activePath)

  if (withoutActive.join('|') !== current.join('|')) {
    previewPaths.value = withoutActive
  }
}

function onWindowPointerUp(e: PointerEvent) {
  window.clearTimeout(armTimer)
  const clicked = pendingEntry
  const activePath = draggingPath.value
  const finalPaths = previewPaths.value
  const insideList = isPointerInsideList(e.clientX, e.clientY)

  pendingEntry = null
  draggingPath.value = null
  ghostBox.value = null

  if (activePath) {
    emit('dragging-change', false)
    if (insideList && props.allowReorder && props.entries.length >= 2 && finalPaths) {
      const original = props.entries.map((item) => item.path)
      if (finalPaths.join('|') !== original.join('|')) {
        const entryMap = new Map(props.entries.map((item) => [item.path, item.fileName]))
        const orderedNames = finalPaths
          .map((p) => entryMap.get(p))
          .filter((n): n is string => Boolean(n))
        // 保持新顺序直到父级 props.entries 随新配置刷新，彻底杜绝松手闪烁和重放动画
        window.clearTimeout(pendingClearPreviewTimer)
        pendingClearPreviewTimer = window.setTimeout(() => {
          previewPaths.value = null
        }, 600)
        emit('reorder', orderedNames)
        return
      }
    }
    previewPaths.value = null
    return
  }

  previewPaths.value = null
  if (clicked && !didMove && e.button === 0) {
    if (props.openMode === 'single') {
      emit('open', clicked, e)
    } else {
      const now = performance.now()
      if (lastClickPath === clicked.path && now - lastClickAt <= 380) {
        lastClickPath = null
        lastClickAt = 0
        selectedPath.value = null
        emit('open', clicked, e)
      } else {
        lastClickPath = clicked.path
        lastClickAt = now
        selectedPath.value = clicked.path
      }
    }
  }
}

onMounted(() => {
  window.addEventListener('pointermove', onWindowPointerMove)
  window.addEventListener('pointerup', onWindowPointerUp)
  window.addEventListener('pointercancel', onWindowPointerUp)
})

onBeforeUnmount(() => {
  window.clearTimeout(tooltipTimer)
  window.clearTimeout(armTimer)
  window.clearTimeout(pendingClearPreviewTimer)
  window.removeEventListener('pointermove', onWindowPointerMove)
  window.removeEventListener('pointerup', onWindowPointerUp)
  window.removeEventListener('pointercancel', onWindowPointerUp)
})
</script>

<template>
  <div ref="listContainerEl">
    <!-- 网格视图（每行 5 列舒适排版 + 仅拖动期间启用 FLIP 动画） -->
    <TransitionGroup
      v-if="viewMode === 'grid'"
      :css="Boolean(draggingPath)"
      :name="draggingPath ? 'sp-sort' : undefined"
      tag="div"
      class="grid gap-1"
      style="grid-template-columns: repeat(auto-fill, minmax(56px, 1fr))"
      :class="{ 'sp-sort-active': Boolean(draggingPath) }"
    >
      <button
        v-for="entry in displayEntries"
        :key="entry.path"
        :ref="(el) => setItemRef(entry.path, el)"
        type="button"
        class="group flex flex-col items-center gap-1 rounded-[var(--sp-radius-control)] px-0.5 py-1.5 text-center transition-colors duration-120 cursor-pointer touch-none"
        :class="
          draggingPath === entry.path || externalDraggingPath === entry.path
            ? 'border border-dashed border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] opacity-35'
            : selectedPath === entry.path
              ? 'bg-[var(--sp-accent-soft)] ring-1 ring-[var(--sp-accent)]/40'
              : 'hover:bg-[var(--sp-surface-subtle-hover)] active:scale-95'
        "
        @mouseenter="onItemMouseEnter(entry, $event)"
        @mouseleave="hideHoverTooltip"
        @pointerdown="onItemPointerDown(entry, $event)"
        @contextmenu.stop.prevent="hideHoverTooltip(); emit('contextmenu', entry, $event)"
      >
        <div class="flex h-[30px] w-[30px] items-center justify-center">
          <img
            v-if="getIcon(entry.path)"
            :src="getIcon(entry.path)"
            alt=""
            class="h-[30px] w-[30px] object-contain transition-transform duration-150 group-hover:scale-105"
            draggable="false"
          />
          <Folder
            v-else-if="entry.isDir"
            class="h-6 w-6 text-[var(--sp-accent)]"
          />
          <FileText
            v-else
            class="h-6 w-6 text-[var(--sp-text-secondary)]"
          />
        </div>
        <span class="line-clamp-2 min-h-[25px] w-full [overflow-wrap:anywhere] text-[10px] leading-[1.24] text-[var(--sp-text-primary)]">
          {{ entry.name }}
        </span>
      </button>
    </TransitionGroup>

    <!-- 列表视图 -->
    <TransitionGroup
      v-else
      :css="Boolean(draggingPath)"
      :name="draggingPath ? 'sp-sort' : undefined"
      tag="div"
      class="space-y-1"
      :class="{ 'sp-sort-active': Boolean(draggingPath) }"
    >
      <button
        v-for="entry in displayEntries"
        :key="entry.path"
        :ref="(el) => setItemRef(entry.path, el)"
        type="button"
        class="group flex w-full items-center gap-2.5 rounded-[var(--sp-radius-control)] px-2 py-1.5 text-left transition-colors duration-120 cursor-pointer touch-none"
        :class="
          draggingPath === entry.path || externalDraggingPath === entry.path
            ? 'border border-dashed border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] opacity-35'
            : selectedPath === entry.path
              ? 'bg-[var(--sp-accent-soft)] ring-1 ring-[var(--sp-accent)]/40'
              : 'hover:bg-[var(--sp-surface-subtle-hover)]'
        "
        @mouseenter="onItemMouseEnter(entry, $event)"
        @mouseleave="hideHoverTooltip"
        @pointerdown="onItemPointerDown(entry, $event)"
        @contextmenu.stop.prevent="hideHoverTooltip(); emit('contextmenu', entry, $event)"
      >
        <div class="flex h-5 w-5 shrink-0 items-center justify-center">
          <img
            v-if="getIcon(entry.path)"
            :src="getIcon(entry.path)"
            alt=""
            class="h-5 w-5 object-contain"
            draggable="false"
          />
          <Folder
            v-else-if="entry.isDir"
            class="h-4 w-4 text-[var(--sp-accent)]"
          />
          <FileText
            v-else
            class="h-4 w-4 text-[var(--sp-text-secondary)]"
          />
        </div>

        <div class="min-w-0 flex-1">
          <div class="truncate text-xs font-medium text-[var(--sp-text-primary)]">
            {{ entry.name }}
          </div>
        </div>

        <span class="shrink-0 text-[10px] text-[var(--sp-text-muted)]">
          {{ entry.isDir ? formatDate(entry.modifiedMs) : formatSize(entry.sizeBytes) }}
        </span>
      </button>
    </TransitionGroup>
  </div>

  <!-- 拖动跟手浮层幽灵 -->
  <Teleport to="body">
    <div
      v-if="ghostBox"
      class="sp-popover-surface pointer-events-none fixed left-0 top-0 z-[75] rounded-[var(--sp-radius-control)] border border-[var(--sp-accent)] shadow-2xl"
      :style="{
        width: `${ghostBox.width}px`,
        height: `${ghostBox.height}px`,
        transform: `translate3d(${ghostBox.x}px, ${ghostBox.y}px, 0) scale(1.04)`,
      }"
    >
      <div
        v-if="viewMode === 'grid'"
        class="flex h-full w-full flex-col items-center justify-center gap-1 px-1 py-2 text-center"
      >
        <img
          v-if="getIcon(ghostBox.entry.path)"
          :src="getIcon(ghostBox.entry.path)"
          alt=""
          class="h-8 w-8 object-contain"
          draggable="false"
        />
        <Folder
          v-else-if="ghostBox.entry.isDir"
          class="h-6 w-6 text-[var(--sp-accent)]"
        />
        <FileText v-else class="h-6 w-6 text-[var(--sp-text-secondary)]" />
        <span class="line-clamp-2 w-full [overflow-wrap:anywhere] text-[10.5px] leading-[1.28] text-[var(--sp-text-primary)]">
          {{ ghostBox.entry.name }}
        </span>
      </div>

      <div v-else class="flex h-full w-full items-center gap-2.5 px-2">
        <img
          v-if="getIcon(ghostBox.entry.path)"
          :src="getIcon(ghostBox.entry.path)"
          alt=""
          class="h-5 w-5 shrink-0 object-contain"
          draggable="false"
        />
        <Folder
          v-else-if="ghostBox.entry.isDir"
          class="h-4 w-4 shrink-0 text-[var(--sp-accent)]"
        />
        <FileText v-else class="h-4 w-4 shrink-0 text-[var(--sp-text-secondary)]" />
        <span class="truncate text-xs font-medium text-[var(--sp-text-primary)]">
          {{ ghostBox.entry.name }}
        </span>
      </div>
    </div>
  </Teleport>

  <!-- 悬浮完整文件名与信息气泡（按真实宽度居中 + 自动贴边防溢出） -->
  <Teleport to="body">
    <Transition
      enter-active-class="transition duration-130 ease-out"
      enter-from-class="opacity-0 scale-95"
      enter-to-class="opacity-100 scale-100"
      leave-active-class="transition duration-90 ease-in"
      leave-from-class="opacity-100 scale-100"
      leave-to-class="opacity-0 scale-95"
    >
      <div
        v-if="hoverTooltip.visible"
        ref="tooltipEl"
        class="sp-popover-surface pointer-events-none fixed z-[85] max-w-[240px] rounded-[9px] px-2.5 py-1.5"
        :style="{
          left: `${hoverTooltip.x}px`,
          top: `${hoverTooltip.y}px`,
          transform: hoverTooltip.below ? 'translateY(0)' : 'translateY(-100%)',
        }"
      >
        <div class="[overflow-wrap:anywhere] text-[11.5px] font-medium leading-snug text-[var(--sp-text-primary)]">
          {{ hoverTooltip.name }}
        </div>
        <div class="mt-0.5 text-[10px] text-[var(--sp-text-muted)]">
          {{ hoverTooltip.meta }}
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
