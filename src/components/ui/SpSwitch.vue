<script setup lang="ts">
const props = withDefaults(
  defineProps<{
    modelValue: boolean
    disabled?: boolean
  }>(),
  {
    disabled: false,
  },
)

const emit = defineEmits<{
  'update:modelValue': [boolean]
}>()

function toggle() {
  if (props.disabled) return
  emit('update:modelValue', !props.modelValue)
}
</script>

<template>
  <button
    type="button"
    role="switch"
    :aria-checked="modelValue"
    :disabled="disabled"
    class="relative inline-flex h-[22px] w-[40px] shrink-0 items-center rounded-full p-[2px] transition-colors duration-200 outline-none focus-visible:ring-2 focus-visible:ring-[var(--sp-accent)] cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
    :class="
      modelValue
        ? 'bg-[var(--sp-accent)]'
        : 'bg-[var(--sp-surface-active)] border border-[var(--sp-card-border)]'
    "
    @click="toggle"
    @keydown.space.prevent="toggle"
    @keydown.enter.prevent="toggle"
  >
    <span
      class="inline-block h-[16px] w-[16px] rounded-full bg-white shadow-sm transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)]"
      :class="modelValue ? 'translate-x-[18px]' : 'translate-x-[1px]'"
    />
  </button>
</template>
