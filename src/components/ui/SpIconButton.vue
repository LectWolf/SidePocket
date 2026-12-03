<script setup lang="ts">
import SpTooltip from './SpTooltip.vue'

withDefaults(
  defineProps<{
    label?: string
    active?: boolean
    danger?: boolean
    size?: 'sm' | 'md'
    tooltipPlacement?: 'top' | 'bottom' | 'left' | 'right'
  }>(),
  {
    label: '',
    active: false,
    danger: false,
    size: 'md',
    tooltipPlacement: 'bottom',
  },
)

defineEmits<{
  click: [MouseEvent]
}>()
</script>

<template>
  <SpTooltip :text="label" :placement="tooltipPlacement">
    <button
      type="button"
      :aria-label="label"
      class="inline-flex items-center justify-center rounded-lg transition-all duration-150 outline-none cursor-pointer active:scale-95"
      :class="[
        size === 'sm' ? 'h-6 w-6' : 'h-7 w-7',
        active
          ? 'bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)]'
          : danger
            ? 'text-[var(--sp-text-secondary)] hover:bg-[var(--sp-danger-soft)] hover:text-[var(--sp-danger)]'
            : 'text-[var(--sp-text-secondary)] hover:bg-[var(--sp-surface-subtle-hover)] hover:text-[var(--sp-text-primary)]',
      ]"
      @click="$emit('click', $event)"
    >
      <slot />
    </button>
  </SpTooltip>
</template>
