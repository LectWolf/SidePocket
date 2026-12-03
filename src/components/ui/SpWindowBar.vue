<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { Minus, X } from 'lucide-vue-next'
import SpIconButton from './SpIconButton.vue'

withDefaults(
  defineProps<{
    title: string
    subtitle?: string
    showMinimize?: boolean
  }>(),
  {
    subtitle: '',
    showMinimize: true,
  },
)

const currentWin = getCurrentWindow()

async function minimize() {
  await currentWin.minimize()
}

async function close() {
  await currentWin.hide()
}
</script>

<template>
  <header
    data-tauri-drag-region
    class="flex h-11 shrink-0 items-center justify-between border-b border-[var(--sp-card-border)] px-4"
  >
    <div data-tauri-drag-region class="flex items-center gap-2.5">
      <slot name="icon" />
      <span data-tauri-drag-region class="text-[13.5px] font-semibold text-[var(--sp-text-primary)]">
        {{ title }}
      </span>
      <span
        v-if="subtitle"
        data-tauri-drag-region
        class="rounded-full bg-[var(--sp-surface-subtle)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--sp-text-muted)]"
      >
        {{ subtitle }}
      </span>
    </div>

    <div class="flex items-center gap-1">
      <SpIconButton v-if="showMinimize" label="最小化" @click="minimize">
        <Minus class="h-3.5 w-3.5" />
      </SpIconButton>
      <SpIconButton label="关闭窗口" danger @click="close">
        <X class="h-3.5 w-3.5" />
      </SpIconButton>
    </div>
  </header>
</template>
