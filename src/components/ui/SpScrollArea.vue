<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'

const viewportEl = ref<HTMLElement | null>(null)
const thumbHeight = ref(0)
const thumbTop = ref(0)
const showThumb = ref(false)
let hideTimer: number | undefined

function updateMetrics() {
  const el = viewportEl.value
  if (!el) return
  const { scrollHeight, clientHeight, scrollTop } = el
  if (scrollHeight <= clientHeight + 1) {
    thumbHeight.value = 0
    return
  }
  const ratio = clientHeight / scrollHeight
  const h = Math.max(28, clientHeight * ratio)
  const maxTop = clientHeight - h
  const progress = scrollTop / (scrollHeight - clientHeight)
  thumbHeight.value = h
  thumbTop.value = progress * maxTop
}

function onScroll() {
  updateMetrics()
  showThumb.value = true
  window.clearTimeout(hideTimer)
  hideTimer = window.setTimeout(() => {
    showThumb.value = false
  }, 900)
}

function onMouseEnter() {
  updateMetrics()
  showThumb.value = true
}

function onMouseLeave() {
  window.clearTimeout(hideTimer)
  hideTimer = window.setTimeout(() => {
    showThumb.value = false
  }, 300)
}

let resizeObserver: ResizeObserver | null = null

onMounted(() => {
  updateMetrics()
  if (viewportEl.value) {
    resizeObserver = new ResizeObserver(updateMetrics)
    resizeObserver.observe(viewportEl.value)
  }
})

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  window.clearTimeout(hideTimer)
})
</script>

<template>
  <div
    class="relative min-h-0 flex-1 overflow-hidden"
    @mouseenter="onMouseEnter"
    @mouseleave="onMouseLeave"
  >
    <div
      ref="viewportEl"
      class="h-full w-full overflow-y-auto overflow-x-hidden"
      @scroll="onScroll"
    >
      <slot />
    </div>

    <!-- 自定义悬浮细滚动条 -->
    <div
      v-if="thumbHeight > 0"
      aria-hidden="true"
      class="pointer-events-none absolute right-[3px] top-0 bottom-0 w-[4px]"
    >
      <div
        class="w-full rounded-full bg-[var(--sp-scrollbar-thumb)] transition-opacity duration-200"
        :class="showThumb ? 'opacity-100' : 'opacity-0'"
        :style="{
          height: `${thumbHeight}px`,
          transform: `translateY(${thumbTop}px)`,
        }"
      />
    </div>
  </div>
</template>
