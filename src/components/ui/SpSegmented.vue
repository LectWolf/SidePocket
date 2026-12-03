<script setup lang="ts">
export interface SegmentedOption<T extends string | number = string> {
  value: T
  label: string
}

const props = defineProps<{
  modelValue: string | number
  options: SegmentedOption<string | number>[]
}>()

const emit = defineEmits<{
  'update:modelValue': [any]
}>()
</script>

<template>
  <div
    role="radiogroup"
    class="inline-flex shrink-0 items-center gap-0.5 rounded-[9px] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] p-[3px]"
  >
    <button
      v-for="opt in props.options"
      :key="String(opt.value)"
      type="button"
      role="radio"
      :aria-checked="props.modelValue === opt.value"
      class="whitespace-nowrap rounded-[6px] px-2.5 py-1 text-xs font-medium transition-all duration-150 cursor-pointer outline-none"
      :class="
        props.modelValue === opt.value
          ? 'bg-[var(--sp-surface-elevated)] text-[var(--sp-text-primary)] shadow-sm'
          : 'text-[var(--sp-text-secondary)] hover:text-[var(--sp-text-primary)]'
      "
      @click="emit('update:modelValue', opt.value)"
    >
      {{ opt.label }}
    </button>
  </div>
</template>
