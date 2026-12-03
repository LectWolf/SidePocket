<script setup lang="ts">
withDefaults(
  defineProps<{
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger'
    size?: 'sm' | 'md'
    disabled?: boolean
  }>(),
  {
    variant: 'secondary',
    size: 'md',
    disabled: false,
  },
)

defineEmits<{
  click: [MouseEvent]
}>()
</script>

<template>
  <button
    type="button"
    :disabled="disabled"
    class="inline-flex shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-[var(--sp-radius-control)] font-medium transition-all duration-150 outline-none focus-visible:ring-2 focus-visible:ring-[var(--sp-accent)] disabled:pointer-events-none disabled:opacity-45 cursor-pointer active:scale-[0.98]"
    :class="[
      size === 'sm' ? 'h-7 px-2.5 text-xs' : 'h-8 px-3.5 text-[13px]',
      variant === 'primary' &&
        'bg-[var(--sp-accent)] text-white hover:bg-[var(--sp-accent-hover)] shadow-sm',
      variant === 'secondary' &&
        'bg-[var(--sp-surface-subtle)] text-[var(--sp-text-primary)] border border-[var(--sp-card-border)] hover:bg-[var(--sp-surface-subtle-hover)]',
      variant === 'ghost' &&
        'bg-transparent text-[var(--sp-text-secondary)] hover:bg-[var(--sp-surface-subtle)] hover:text-[var(--sp-text-primary)]',
      variant === 'danger' &&
        'bg-[var(--sp-danger-soft)] text-[var(--sp-danger)] hover:brightness-110',
    ]"
    @click="$emit('click', $event)"
  >
    <slot />
  </button>
</template>
