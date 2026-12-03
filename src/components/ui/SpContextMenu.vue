<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { ContextMenuItem } from '@/types/app'

const props = defineProps<{
  visible: boolean
  x: number
  y: number
  items: ContextMenuItem[]
  customStyle?: Record<string, string>
}>()

const emit = defineEmits<{
  close: []
  select: [string]
}>()

const menuEl = ref<HTMLElement | null>(null)
const armedId = ref<string | null>(null)

watch(
  () => props.visible,
  (v) => {
    if (!v) armedId.value = null
  },
)

const positionStyle = computed(() => {
  if (props.customStyle) {
    return props.customStyle
  }
  const estWidth = 196
  const estHeight = props.items.length * 32 + 16
  const maxX = Math.max(8, window.innerWidth - estWidth - 8)
  const maxY = Math.max(8, window.innerHeight - estHeight - 8)
  return {
    left: `${Math.min(Math.max(6, props.x), maxX)}px`,
    top: `${Math.min(Math.max(6, props.y), maxY)}px`,
  }
})

function handlePointerDown(e: PointerEvent) {
  if (!props.visible) return
  if (menuEl.value && !menuEl.value.contains(e.target as Node)) {
    emit('close')
  }
}

function handleKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && props.visible) {
    emit('close')
  }
}

function onItemClick(item: ContextMenuItem) {
  if (item.disabled || item.divider || item.header) return
  if (item.confirmLabel && armedId.value !== item.id) {
    armedId.value = item.id
    return
  }
  armedId.value = null
  emit('select', item.id)
  emit('close')
}

onMounted(() => {
  window.addEventListener('pointerdown', handlePointerDown)
  window.addEventListener('keydown', handleKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('pointerdown', handlePointerDown)
  window.removeEventListener('keydown', handleKeydown)
})
</script>

<template>
  <Teleport to="body">
    <Transition
      enter-active-class="transition duration-120 ease-out"
      enter-from-class="opacity-0 scale-95"
      enter-to-class="opacity-100 scale-100"
      leave-active-class="transition duration-90 ease-in"
      leave-from-class="opacity-100 scale-100"
      leave-to-class="opacity-0 scale-95"
    >
      <div
        v-if="visible"
        ref="menuEl"
        role="menu"
        :style="positionStyle"
        class="sp-popover-surface fixed z-[100] min-w-[178px] space-y-0.5 rounded-[10px] p-1.5"
      >
        <template v-for="item in items" :key="item.id">
          <div
            v-if="item.divider"
            class="my-1 h-[1px] bg-[var(--sp-card-border)]"
          />
          <div
            v-else-if="item.header"
            class="px-2.5 py-1 text-[10.5px] font-medium tracking-wide text-[var(--sp-text-muted)]"
          >
            {{ item.label }}
          </div>
          <button
            v-else
            type="button"
            role="menuitem"
            :disabled="item.disabled"
            class="flex w-full items-center justify-between gap-3 rounded-[7px] px-2.5 py-1.5 text-left text-xs font-medium transition-all duration-150 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
            :class="
              armedId === item.id
                ? 'bg-[var(--sp-danger)] text-white shadow-sm'
                : item.danger
                  ? 'text-[var(--sp-danger)] hover:bg-[var(--sp-danger-soft)]'
                  : 'text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle-hover)]'
            "
            @click="onItemClick(item)"
          >
            <span class="flex items-center gap-2 truncate">
              <component :is="item.icon" v-if="item.icon" class="h-3.5 w-3.5 shrink-0 opacity-85" />
              <span class="truncate">
                {{ armedId === item.id && item.confirmLabel ? item.confirmLabel : item.label }}
              </span>
            </span>
            <span v-if="item.shortcut" class="text-[10.5px] opacity-65">
              {{ item.shortcut }}
            </span>
          </button>
        </template>
      </div>
    </Transition>
  </Teleport>
</template>
