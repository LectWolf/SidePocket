<script setup lang="ts">
import { ref } from 'vue'
import { X } from 'lucide-vue-next'

const props = withDefaults(
  defineProps<{
    modelValue: string
    placeholder?: string
    clearable?: boolean
    shortcutHint?: string
  }>(),
  {
    placeholder: '',
    clearable: true,
    shortcutHint: '',
  },
)

const emit = defineEmits<{
  'update:modelValue': [string]
}>()

const inputEl = ref<HTMLInputElement | null>(null)
const focused = ref(false)

function focus() {
  inputEl.value?.focus()
}

function clear() {
  emit('update:modelValue', '')
  inputEl.value?.focus()
}

defineExpose({ focus })
</script>

<template>
  <div
    class="flex h-8 w-full items-center gap-2 rounded-[var(--sp-radius-control)] border px-2.5 transition-all duration-150"
    :class="
      focused
        ? 'border-[var(--sp-accent)] bg-[var(--sp-surface-subtle-hover)]'
        : 'border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] hover:bg-[var(--sp-surface-subtle-hover)]'
    "
  >
    <span class="flex shrink-0 items-center text-[var(--sp-text-muted)]">
      <slot name="prefix" />
    </span>
    <input
      ref="inputEl"
      type="text"
      :value="props.modelValue"
      :placeholder="placeholder"
      class="w-full min-w-0 bg-transparent text-[12.5px] text-[var(--sp-text-primary)] outline-none select-text"
      @focus="focused = true"
      @blur="focused = false"
      @input="emit('update:modelValue', ($event.target as HTMLInputElement).value)"
    />
    <button
      v-if="clearable && props.modelValue"
      type="button"
      class="flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[var(--sp-text-muted)] hover:bg-[var(--sp-surface-active)] hover:text-[var(--sp-text-primary)] cursor-pointer"
      @click="clear"
    >
      <X class="h-3 w-3" />
    </button>
    <span
      v-else-if="shortcutHint && !focused"
      class="shrink-0 rounded px-1.5 py-0.5 text-[10px] font-medium text-[var(--sp-text-muted)] bg-[var(--sp-surface-subtle)]"
    >
      {{ shortcutHint }}
    </span>
  </div>
</template>
