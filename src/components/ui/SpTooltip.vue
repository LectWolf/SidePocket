<script setup lang="ts">
import { ref } from 'vue'

withDefaults(
  defineProps<{
    text: string
    placement?: 'top' | 'bottom' | 'left' | 'right'
  }>(),
  {
    placement: 'bottom',
  },
)

const visible = ref(false)
let timer: number | undefined

function show() {
  window.clearTimeout(timer)
  timer = window.setTimeout(() => {
    visible.value = true
  }, 320)
}

function hide() {
  window.clearTimeout(timer)
  visible.value = false
}
</script>

<template>
  <span class="relative inline-flex" @mouseenter="show" @mouseleave="hide" @pointerdown="hide">
    <slot />
    <Transition
      enter-active-class="transition duration-150 ease-out"
      enter-from-class="opacity-0 scale-95"
      enter-to-class="opacity-100 scale-100"
      leave-active-class="transition duration-100 ease-in"
      leave-from-class="opacity-100 scale-100"
      leave-to-class="opacity-0 scale-95"
    >
      <span
        v-if="visible && text"
        role="tooltip"
        class="sp-popover-surface pointer-events-none absolute z-50 whitespace-nowrap rounded-md px-2 py-1 text-[11px] font-medium text-[var(--sp-text-primary)]"
        :class="{
          'bottom-full left-1/2 mb-1.5 -translate-x-1/2': placement === 'top',
          'top-full left-1/2 mt-1.5 -translate-x-1/2': placement === 'bottom',
          'right-full top-1/2 mr-1.5 -translate-y-1/2': placement === 'left',
          'left-full top-1/2 ml-1.5 -translate-y-1/2': placement === 'right',
        }"
      >
        {{ text }}
      </span>
    </Transition>
  </span>
</template>
