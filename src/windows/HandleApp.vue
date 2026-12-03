<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { ArrowLeftRight, FolderOpen, Power, Search, Settings } from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpContextMenu from '@/components/ui/SpContextMenu.vue'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type { ContextMenuItem } from '@/types/app'

const store = useAppStore()
const hovered = ref(false)
const dragging = ref(false)
const menuState = ref({ visible: false, x: 0, y: 0 })

let hoverOpenTimer: number | undefined
let rafPending = false
let dragStartY = 0
let dragStartX = 0
let dragMoved = false

const isRight = computed(() => store.state.dockSide === 'right')

const menuItems = computed<ContextMenuItem[]>(() => [
  { id: 'open', label: '打开侧栏', icon: FolderOpen },
  { id: 'launcher', label: '打开快捷搜索', icon: Search },
  { id: 'settings', label: '打开设置', icon: Settings },
  {
    id: 'flip',
    label: isRight.value ? '停靠到屏幕左侧' : '停靠到屏幕右侧',
    icon: ArrowLeftRight,
  },
  { id: 'div-1', label: '', divider: true },
  { id: 'exit', label: '退出 SidePocket', icon: Power, danger: true },
])

function onMouseEnter() {
  hovered.value = true
}

function onMouseLeave() {
  hovered.value = false
  window.clearTimeout(hoverOpenTimer)
}

function onOpenZoneEnter() {
  if (store.state.hoverToOpen && !dragging.value && !menuState.value.visible) {
    window.clearTimeout(hoverOpenTimer)
    hoverOpenTimer = window.setTimeout(() => {
      void store.openDrawer(true)
    }, 120)
  }
}

function cancelHoverOpen() {
  window.clearTimeout(hoverOpenTimer)
}

function onGripPointerDown(e: PointerEvent) {
  if (e.button !== 0) return
  e.preventDefault()
  cancelHoverOpen()
  dragging.value = true
  dragMoved = false
  dragStartX = e.screenX
  dragStartY = e.screenY
  ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
}

function onGripPointerMove(e: PointerEvent) {
  if (!dragging.value) return
  if (Math.abs(e.screenX - dragStartX) > 3 || Math.abs(e.screenY - dragStartY) > 3) {
    dragMoved = true
  }
  if (!rafPending) {
    rafPending = true
    window.requestAnimationFrame(() => {
      rafPending = false
      void ipc.dragHandleTo()
    })
  }
}

function onGripPointerUp(e: PointerEvent) {
  if (!dragging.value) return
  dragging.value = false
  try {
    ;(e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId)
  } catch {
    // ignore release errors
  }
}

function onPillClick() {
  if (dragMoved || dragging.value) {
    dragMoved = false
    return
  }
  void store.openDrawer(true)
}

function onContextMenu(e: MouseEvent) {
  e.preventDefault()
  menuState.value = {
    visible: true,
    x: e.clientX,
    y: e.clientY,
  }
}

function onMenuSelect(id: string) {
  if (id === 'open') void store.openDrawer(true)
  else if (id === 'launcher') void store.openLauncher()
  else if (id === 'settings') void store.openSettings()
  else if (id === 'flip') void store.setDockSide(isRight.value ? 'left' : 'right')
  else if (id === 'exit') void store.exitApp()
}

let unlistenDrop: (() => void) | null = null

onMounted(async () => {
  void store.init()
  unlistenDrop = await getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === 'enter' || event.payload.type === 'over') {
      void store.openDrawer(true)
    }
  })
})

onBeforeUnmount(() => {
  window.clearTimeout(hoverOpenTimer)
  unlistenDrop?.()
  store.dispose()
})
</script>

<template>
  <div
    class="flex h-full w-full items-center"
    :class="isRight ? 'justify-end' : 'justify-start'"
    @mouseenter="onMouseEnter"
    @mouseleave="onMouseLeave"
    @contextmenu="onContextMenu"
  >
    <div
      class="flex h-[90px] w-[30px] flex-col items-center justify-between py-2.5 backdrop-blur-xl transition-all duration-180 ease-[cubic-bezier(0.16,1,0.3,1)]"
      :class="[
        isRight
          ? 'rounded-l-[13px] border-y border-l'
          : 'rounded-r-[13px] border-y border-r',
        hovered || dragging ? 'w-[33px] opacity-98' : 'opacity-58',
      ]"
      :style="{
        background: 'var(--sp-handle-bg)',
        borderColor: 'var(--sp-handle-border)',
        boxShadow: 'var(--sp-shadow-sm)',
      }"
    >
      <button
        type="button"
        aria-label="打开 SidePocket 侧栏"
        class="flex h-7 w-7 items-center justify-center rounded-lg transition-transform duration-150 hover:scale-105 active:scale-95 cursor-pointer"
        @mouseenter="onOpenZoneEnter"
        @mouseleave="cancelHoverOpen"
        @click="onPillClick"
      >
        <SidePocketMark :size="18" />
      </button>

      <div
        role="slider"
        aria-label="拖动调整胶囊位置"
        class="flex h-7 w-full items-center justify-center touch-none"
        :class="dragging ? 'cursor-grabbing' : 'cursor-grab'"
        @mouseenter="cancelHoverOpen"
        @pointerdown="onGripPointerDown"
        @pointermove="onGripPointerMove"
        @pointerup="onGripPointerUp"
        @pointercancel="onGripPointerUp"
      >
        <div class="grid grid-cols-3 gap-[3px] opacity-55">
          <span
            v-for="i in 6"
            :key="i"
            class="h-[2.5px] w-[2.5px] rounded-full bg-[var(--sp-text-secondary)]"
          />
        </div>
      </div>
    </div>

    <SpContextMenu
      :visible="menuState.visible"
      :x="menuState.x"
      :y="menuState.y"
      :items="menuItems"
      @close="menuState.visible = false"
      @select="onMenuSelect"
    />
  </div>
</template>
