<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { ArrowLeftRight, FolderOpen, Monitor, Power, Search, Settings } from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import SpContextMenu from '@/components/ui/SpContextMenu.vue'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type { ContextMenuItem } from '@/types/app'

const store = useAppStore()
const hovered = ref(false)
const dragging = ref(false)
const capsuleTop = ref(0)
const menuResizing = ref(false)
const menuState = ref({ visible: false, x: 0, y: 0 })
const capsuleEl = ref<HTMLElement | null>(null)

const nextFrame = () => new Promise<void>((r) => window.requestAnimationFrame(() => r()))

let hoverOpenTimer: number | undefined
let rafId: number | undefined
let dragInFlight = false
let dragStartY = 0
let dragStartX = 0
let dragMoved = false
let dragGrabOffsetY = 86
let suppressOpenUntil = 0
let activePointerId: number | null = null
let activeCaptureEl: HTMLElement | null = null

const isRight = computed(() => store.state.dockSide === 'right')
const menuPositionStyle = computed<Record<string, string>>(() => {
  const style: Record<string, string> = isRight.value
    ? { right: '44px', top: '8px', maxWidth: '234px' }
    : { left: '44px', top: '8px', maxWidth: '234px' }
  return style
})

const menuItems = computed<ContextMenuItem[]>(() => {
  const desktopItems: ContextMenuItem[] =
    store.state.monitors.length > 1
      ? [
          ...store.state.monitors.map((m) => ({
            id: `desktop:${m.name}`,
            label: `显示${m.label}桌面`,
            icon: Monitor,
          })),
          { id: 'desktop-all', label: '显示全部桌面', icon: Monitor },
        ]
      : [{ id: 'desktop-all', label: '显示桌面', icon: Monitor }]

  return [
    { id: 'open', label: '打开侧栏', icon: FolderOpen },
    { id: 'launcher', label: '打开快捷搜索', icon: Search },
    ...desktopItems,
    { id: 'settings', label: '打开设置', icon: Settings },
    {
      id: 'flip',
      label: isRight.value ? '停靠到屏幕左侧' : '停靠到屏幕右侧',
      icon: ArrowLeftRight,
    },
    { id: 'div-1', label: '', divider: true },
    { id: 'exit', label: '退出 SidePocket', icon: Power, danger: true },
  ]
})

function onMouseEnter() {
  hovered.value = true
}

function onMouseLeave() {
  hovered.value = false
  window.clearTimeout(hoverOpenTimer)
}

function onOpenZoneEnter(e: MouseEvent) {
  if (
    !store.state.hoverToOpen ||
    dragging.value ||
    menuState.value.visible ||
    e.buttons !== 0 ||
    Date.now() < suppressOpenUntil
  ) {
    return
  }
  window.clearTimeout(hoverOpenTimer)
  hoverOpenTimer = window.setTimeout(() => {
    if (dragging.value || menuState.value.visible || Date.now() < suppressOpenUntil) return
    void store.openDrawer(true)
  }, 100)
}

function cancelHoverOpen() {
  window.clearTimeout(hoverOpenTimer)
}

function onGripPointerDown(e: PointerEvent) {
  if (e.button !== 0) return
  e.preventDefault()
  cancelHoverOpen()
  if (menuState.value.visible) {
    void closeMenu()
  }
  const rect = capsuleEl.value?.getBoundingClientRect()
  dragGrabOffsetY = rect
    ? Math.max(0, Math.min(96, e.clientY - rect.top))
    : Math.max(0, Math.min(96, e.clientY - capsuleTop.value))
  suppressOpenUntil = Date.now() + 1000
  dragging.value = true
  dragMoved = false
  dragStartX = e.screenX
  dragStartY = e.screenY
  activePointerId = e.pointerId
  activeCaptureEl = e.currentTarget as HTMLElement
  try {
    activeCaptureEl.setPointerCapture(e.pointerId)
  } catch {
    // ignore
  }
}

function stopDrag() {
  if (!dragging.value) return
  dragging.value = false
  cancelHoverOpen()
  suppressOpenUntil = Date.now() + 450
  if (rafId !== undefined) {
    window.cancelAnimationFrame(rafId)
    rafId = undefined
  }
  if (activeCaptureEl && activePointerId !== null) {
    try {
      if (activeCaptureEl.hasPointerCapture(activePointerId)) {
        activeCaptureEl.releasePointerCapture(activePointerId)
      }
    } catch {
      // ignore release errors
    }
  }
  activePointerId = null
  activeCaptureEl = null
  const moved = dragMoved
  dragMoved = false
  if (moved) {
    void ipc.dragHandleTo(true, dragGrabOffsetY)
  }
}

function onGripPointerMove(e: PointerEvent) {
  if (!dragging.value) return
  if ((e.buttons & 1) === 0) {
    stopDrag()
    return
  }
  if (Math.abs(e.screenX - dragStartX) > 3 || Math.abs(e.screenY - dragStartY) > 3) {
    dragMoved = true
  }
  if (!dragMoved) return
  if (rafId === undefined && !dragInFlight) {
    rafId = window.requestAnimationFrame(() => {
      rafId = undefined
      if (!dragging.value) return
      dragInFlight = true
      void ipc.dragHandleTo(false, dragGrabOffsetY).finally(() => {
        dragInFlight = false
      })
    })
  }
}

function onPillClick() {
  if (dragMoved || dragging.value || Date.now() < suppressOpenUntil) {
    dragMoved = false
    return
  }
  void store.openDrawer(true)
}

async function closeMenu() {
  if (!menuState.value.visible && capsuleTop.value === 0) return
  menuState.value.visible = false
  menuResizing.value = true
  await ipc.setHandleMenuOpen(false, 0)
  capsuleTop.value = 0
  await nextTick()
  await nextFrame()
  menuResizing.value = false
}

async function onContextMenu(e: MouseEvent) {
  e.preventDefault()
  e.stopPropagation()
  stopDrag()
  cancelHoverOpen()
  if (menuResizing.value) return
  menuResizing.value = true
  await nextTick()
  const layout = await ipc.setHandleMenuOpen(true, menuItems.value.length)
  if (!layout) {
    menuResizing.value = false
    return
  }
  capsuleTop.value = layout.capsuleTop
  await nextTick()
  await nextFrame()
  menuState.value = {
    visible: true,
    x: layout.menuX,
    y: layout.menuY,
  }
  menuResizing.value = false
}

function onMenuSelect(id: string) {
  closeMenu()
  if (id === 'open') void store.openDrawer(true)
  else if (id === 'launcher') void store.openLauncher()
  else if (id === 'desktop-all') void store.showDesktop()
  else if (id.startsWith('desktop:')) void store.showDesktop(id.slice('desktop:'.length))
  else if (id === 'settings') void store.openSettings()
  else if (id === 'flip') void store.setDockSide(isRight.value ? 'left' : 'right')
  else if (id === 'exit') void store.exitApp()
}

let unlistenCloseMenu: (() => void) | null = null

onMounted(async () => {
  void store.init()
  window.addEventListener('pointerup', stopDrag)
  window.addEventListener('pointercancel', stopDrag)
  window.addEventListener('blur', stopDrag)
  unlistenCloseMenu = await ipc.onHandleCloseMenu(() => {
    menuState.value.visible = false
    capsuleTop.value = 0
    menuResizing.value = false
  })
})

onBeforeUnmount(() => {
  stopDrag()
  window.clearTimeout(hoverOpenTimer)
  window.removeEventListener('pointerup', stopDrag)
  window.removeEventListener('pointercancel', stopDrag)
  window.removeEventListener('blur', stopDrag)
  unlistenCloseMenu?.()
  store.dispose()
})
</script>

<template>
  <div
    class="flex h-full w-full items-start"
    :class="isRight ? 'justify-end' : 'justify-start'"
    @mouseenter="onMouseEnter"
    @mouseleave="onMouseLeave"
    @mousedown.self="closeMenu"
    @dragenter.prevent
    @dragover.prevent
    @contextmenu.prevent.stop="onContextMenu"
  >
    <!-- 贴死显示器边缘零留白：上部大面积展开热区 + 底部紧凑抓手条 -->
    <div
      ref="capsuleEl"
      class="flex h-[96px] w-[30px] flex-col overflow-hidden backdrop-blur-xl"
      :class="[
        menuResizing
          ? 'opacity-0 transition-none'
          : 'transition-[width,opacity] duration-150 ease-[cubic-bezier(0.16,1,0.3,1)]',
        isRight
          ? 'rounded-l-[13px] border-y border-l'
          : 'rounded-r-[13px] border-y border-r',
        !menuResizing && (hovered || dragging || menuState.visible ? 'w-[34px] opacity-98' : 'opacity-65'),
      ]"
      :style="{
        marginTop: `${capsuleTop}px`,
        background: 'var(--sp-handle-bg)',
        borderColor: 'var(--sp-handle-border)',
        boxShadow: 'var(--sp-shadow-sm)',
      }"
    >
      <button
        type="button"
        aria-label="打开 SidePocket 侧栏"
        class="flex flex-1 w-full items-center justify-center outline-none focus:outline-none select-none transition-transform duration-150 hover:scale-105 active:scale-95 cursor-pointer"
        @mouseenter="onOpenZoneEnter"
        @mouseleave="cancelHoverOpen"
        @click="onPillClick"
      >
        <SidePocketMark :size="18" />
      </button>

      <div
        aria-label="拖动调整胶囊位置"
        class="flex h-[20px] w-full shrink-0 items-center justify-center border-t border-[var(--sp-handle-border)]/45 outline-none select-none touch-none transition-colors hover:bg-[var(--sp-surface-subtle-hover)]"
        :class="dragging ? 'cursor-grabbing' : 'cursor-grab'"
        @mouseenter="cancelHoverOpen"
        @pointerdown="onGripPointerDown"
        @pointermove="onGripPointerMove"
        @pointerup="stopDrag"
        @pointercancel="stopDrag"
        @lostpointercapture="stopDrag"
      >
        <div class="grid grid-cols-3 gap-[3px] opacity-60">
          <span
            v-for="i in 3"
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
      :custom-style="menuPositionStyle"
      :items="menuItems"
      @close="closeMenu"
      @select="onMenuSelect"
    />
  </div>
</template>
