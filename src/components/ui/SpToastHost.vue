<script setup lang="ts">
import { useToast, type ToastItem } from '@/composables/useToast'

withDefaults(
  defineProps<{
    bottomClass?: string
  }>(),
  {
    bottomClass: 'bottom-4',
  },
)

const { toasts, dismiss } = useToast()

async function runAction(item: ToastItem) {
  if (!item.action) return
  dismiss(item.id)
  await item.action.onClick()
}
</script>

<template>
  <Teleport to="body">
    <div
      class="pointer-events-none fixed left-1/2 z-[120] flex -translate-x-1/2 flex-col items-center gap-1.5"
      :class="bottomClass"
    >
      <TransitionGroup
        enter-active-class="transition duration-180 ease-out"
        enter-from-class="opacity-0 translate-y-2 scale-95"
        enter-to-class="opacity-100 translate-y-0 scale-100"
        leave-active-class="transition duration-130 ease-in"
        leave-from-class="opacity-100 translate-y-0 scale-100"
        leave-to-class="opacity-0 translate-y-1 scale-95"
      >
        <div
          v-for="item in toasts"
          :key="item.id"
          class="sp-popover-surface pointer-events-auto flex items-center gap-2 rounded-full py-1.5 pl-3.5 pr-2 text-xs font-medium text-[var(--sp-text-primary)]"
        >
          <span
            class="h-1.5 w-1.5 shrink-0 rounded-full"
            :class="{
              'bg-[var(--sp-accent)]': item.tone === 'info',
              'bg-[var(--sp-success)]': item.tone === 'success',
              'bg-[var(--sp-warning)]': item.tone === 'warning',
              'bg-[var(--sp-danger)]': item.tone === 'danger',
            }"
          />
          <button
            type="button"
            class="cursor-pointer whitespace-nowrap"
            @click="dismiss(item.id)"
          >
            {{ item.message }}
          </button>
          <button
            v-if="item.action"
            type="button"
            class="ml-0.5 rounded-full bg-[var(--sp-accent-soft)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--sp-accent-text)] hover:brightness-110 cursor-pointer whitespace-nowrap"
            @click="runAction(item)"
          >
            {{ item.action.label }}
          </button>
        </div>
      </TransitionGroup>
    </div>
  </Teleport>
</template>
