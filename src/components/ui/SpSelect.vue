<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Check, ChevronDown } from 'lucide-vue-next'

export interface SelectOption<T extends string = string> {
  value: T
  label: string
  description?: string
}

const props = defineProps<{
  modelValue: string
  options: SelectOption[]
  placeholder?: string
}>()

const emit = defineEmits<{
  'update:modelValue': [any]
}>()

const open = ref(false)
const rootEl = ref<HTMLElement | null>(null)

const selectedOption = computed(() =>
  props.options.find((opt) => opt.value === props.modelValue),
)

function select(value: string) {
  emit('update:modelValue', value)
  open.value = false
}

function handleOutsideClick(e: PointerEvent) {
  if (!open.value) return
  if (rootEl.value && !rootEl.value.contains(e.target as Node)) {
    open.value = false
  }
}

function handleKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && open.value) {
    open.value = false
  }
}

onMounted(() => {
  window.addEventListener('pointerdown', handleOutsideClick)
  window.addEventListener('keydown', handleKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('pointerdown', handleOutsideClick)
  window.removeEventListener('keydown', handleKeydown)
})
</script>

<template>
  <div ref="rootEl" class="relative inline-block min-w-[190px]">
    <button
      type="button"
      role="combobox"
      :aria-expanded="open"
      class="flex h-8 w-full items-center justify-between gap-2 rounded-[var(--sp-radius-control)] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-3 text-[12.5px] font-medium text-[var(--sp-text-primary)] transition-colors hover:bg-[var(--sp-surface-subtle-hover)] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-[var(--sp-accent)]"
      @click="open = !open"
    >
      <span class="truncate">{{ selectedOption?.label ?? placeholder ?? '请选择' }}</span>
      <ChevronDown
        class="h-3.5 w-3.5 shrink-0 text-[var(--sp-text-muted)] transition-transform duration-150"
        :class="open ? 'rotate-180' : ''"
      />
    </button>

    <Transition
      enter-active-class="transition duration-150 ease-out"
      enter-from-class="opacity-0 -translate-y-1 scale-98"
      enter-to-class="opacity-100 translate-y-0 scale-100"
      leave-active-class="transition duration-100 ease-in"
      leave-from-class="opacity-100 translate-y-0 scale-100"
      leave-to-class="opacity-0 -translate-y-1 scale-98"
    >
      <div
        v-if="open"
        role="listbox"
        class="sp-popover-surface absolute right-0 top-full z-50 mt-1.5 w-64 space-y-1 rounded-[10px] p-1.5"
      >
        <button
          v-for="opt in props.options"
          :key="opt.value"
          type="button"
          role="option"
          :aria-selected="opt.value === props.modelValue"
          class="flex w-full items-start justify-between gap-2 rounded-[7px] px-2.5 py-2 text-left transition-colors cursor-pointer"
          :class="
            opt.value === props.modelValue
              ? 'bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)]'
              : 'text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle-hover)]'
          "
          @click="select(opt.value)"
        >
          <span class="min-w-0">
            <span class="block text-xs font-medium">{{ opt.label }}</span>
            <span
              v-if="opt.description"
              class="mt-0.5 block text-[11px] leading-snug text-[var(--sp-text-muted)]"
            >
              {{ opt.description }}
            </span>
          </span>
          <Check
            v-if="opt.value === props.modelValue"
            class="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--sp-accent)]"
          />
        </button>
      </div>
    </Transition>
  </div>
</template>
