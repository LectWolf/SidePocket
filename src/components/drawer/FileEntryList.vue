<script setup lang="ts">
import { FileText, Folder } from 'lucide-vue-next'
import type { FileEntry } from '@/types/app'

defineProps<{
  entries: FileEntry[]
  viewMode: 'grid' | 'list'
  getIcon: (path: string) => string | undefined
}>()

const emit = defineEmits<{
  open: [entry: FileEntry, event: MouseEvent]
  contextmenu: [entry: FileEntry, event: MouseEvent]
}>()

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
</script>

<template>
  <!-- 网格视图（每行 4 列，高清图标 + 单行省略） -->
  <div v-if="viewMode === 'grid'" class="grid grid-cols-4 gap-1.5">
    <button
      v-for="entry in entries"
      :key="entry.path"
      type="button"
      class="group flex flex-col items-center gap-1 rounded-[var(--sp-radius-control)] px-1.5 py-2 text-center transition-all duration-120 hover:bg-[var(--sp-surface-subtle-hover)] active:scale-95 cursor-pointer"
      @click="emit('open', entry, $event)"
      @contextmenu.stop.prevent="emit('contextmenu', entry, $event)"
    >
      <div class="flex h-8 w-8 items-center justify-center">
        <img
          v-if="getIcon(entry.path)"
          :src="getIcon(entry.path)"
          alt=""
          class="h-8 w-8 object-contain transition-transform duration-150 group-hover:scale-105"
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
      <span class="w-full truncate text-[11px] leading-tight text-[var(--sp-text-primary)]">
        {{ entry.name }}
      </span>
    </button>
  </div>

  <!-- 列表视图 -->
  <div v-else class="space-y-1">
    <button
      v-for="entry in entries"
      :key="entry.path"
      type="button"
      class="group flex w-full items-center gap-2.5 rounded-[var(--sp-radius-control)] px-2 py-1.5 text-left transition-colors duration-120 hover:bg-[var(--sp-surface-subtle-hover)] cursor-pointer"
      @click="emit('open', entry, $event)"
      @contextmenu.stop.prevent="emit('contextmenu', entry, $event)"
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
  </div>
</template>
