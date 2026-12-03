<script setup lang="ts">
import { useToast } from '@/composables/useToast'

const { toasts, dismiss } = useToast()
</script>

<template>
  <Teleport to="body">
    <div class="pointer-events-none fixed bottom-4 left-1/2 z-[120] flex -translate-x-1/2 flex-col items-center gap-1.5">
      <TransitionGroup
        enter-active-class="transition duration-180 ease-out"
        enter-from-class="opacity-0 translate-y-2 scale-95"
        enter-to-class="opacity-100 translate-y-0 scale-100"
        leave-active-class="transition duration-130 ease-in"
        leave-from-class="opacity-100 translate-y-0 scale-100"
        leave-to-class="opacity-0 translate-y-1 scale-95"
      >
        <button
          v-for="item in toasts"
          :key="item.id"
          type="button"
          class="sp-popover-surface pointer-events-auto flex items-center gap-2 rounded-full px-3.5 py-1.5 text-xs font-medium text-[var(--sp-text-primary)] cursor-pointer"
          @click="dismiss(item.id)"
        >
          <span
            class="h-1.5 w-1.5 rounded-full"
            :class="{
              'bg-[var(--sp-accent)]': item.tone === 'info',
              'bg-[var(--sp-success)]': item.tone === 'success',
              'bg-[var(--sp-warning)]': item.tone === 'warning',
              'bg-[var(--sp-danger)]': item.tone === 'danger',
            }"
          />
          <span>{{ item.message }}</span>
        </button>
      </TransitionGroup>
    </div>
  </Teleport>
</template>
