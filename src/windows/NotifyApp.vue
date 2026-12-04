<script setup lang="ts">
import { AlertTriangle, Bell, CheckCircle2, Info, X, XCircle } from 'lucide-vue-next'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type { DispatchedNotification, NotificationAction } from '@/types/app'

interface NotifyCardState {
  notif: DispatchedNotification
  remainingMs: number
  totalMs: number
  paused: boolean
  imageFailed: boolean
}

const store = useAppStore()
const stackEl = ref<HTMLElement | null>(null)
const items = ref<NotifyCardState[]>([])
const lastTickAt = ref(Date.now())

let tickTimer: number | undefined
let hideTimer: number | undefined
let resizeObserver: ResizeObserver | null = null
let unlistenPush: (() => void) | null = null
let unlistenDismiss: (() => void) | null = null
let audioCtx: AudioContext | null = null

const isTopAnchor = computed(
  () =>
    store.state.notificationPosition === 'top-left' ||
    store.state.notificationPosition === 'top-right',
)

const orderedItems = computed(() =>
  isTopAnchor.value ? [...items.value].reverse() : items.value,
)

function playNotifySound(kind: DispatchedNotification['sound']) {
  if (!kind || kind === 'none') return
  try {
    const AudioCtor = window.AudioContext
    if (!AudioCtor) return
    if (!audioCtx) audioCtx = new AudioCtor()
    if (audioCtx.state === 'suspended') {
      void audioCtx.resume()
    }
    const ctx = audioCtx
    const now = ctx.currentTime

    const beep = (freq: number, start: number, dur: number, gainPeak = 0.08) => {
      const osc = ctx.createOscillator()
      const gain = ctx.createGain()
      osc.type = kind === 'alert' ? 'triangle' : 'sine'
      osc.frequency.setValueAtTime(freq, now + start)
      gain.gain.setValueAtTime(0.0001, now + start)
      gain.gain.exponentialRampToValueAtTime(gainPeak, now + start + 0.015)
      gain.gain.exponentialRampToValueAtTime(0.0001, now + start + dur)
      osc.connect(gain)
      gain.connect(ctx.destination)
      osc.start(now + start)
      osc.stop(now + start + dur + 0.02)
    }

    if (kind === 'chime') {
      beep(659.25, 0, 0.14, 0.075)
      beep(880, 0.09, 0.22, 0.085)
    } else if (kind === 'alert') {
      beep(784, 0, 0.12, 0.09)
      beep(622.25, 0.14, 0.18, 0.09)
    } else {
      beep(740, 0, 0.15, 0.065)
    }
  } catch {
    // ignore Web Audio errors
  }
}

function sanitizeNotifyHtml(rawHtml: string | null): string {
  if (!rawHtml) return ''
  try {
    const doc = new DOMParser().parseFromString(rawHtml, 'text/html')
    const allowedTags = new Set([
      'b',
      'strong',
      'i',
      'em',
      'u',
      's',
      'code',
      'pre',
      'span',
      'div',
      'p',
      'br',
      'small',
      'ul',
      'ol',
      'li',
      'a',
    ])
    const walk = (node: Node) => {
      for (const child of Array.from(node.childNodes)) {
        if (child.nodeType === Node.ELEMENT_NODE) {
          const el = child as HTMLElement
          const tag = el.tagName.toLowerCase()
          if (!allowedTags.has(tag)) {
            if (['script', 'style', 'iframe', 'object', 'embed'].includes(tag)) {
              el.remove()
            } else {
              const span = doc.createElement('span')
              span.textContent = el.textContent ?? ''
              el.replaceWith(span)
            }
            continue
          }
          for (const attr of Array.from(el.attributes)) {
            const name = attr.name.toLowerCase()
            if (name.startsWith('on') || name === 'srcdoc') {
              el.removeAttribute(attr.name)
              continue
            }
            if (name === 'href') {
              const v = attr.value.trim().toLowerCase()
              if (!v.startsWith('http://') && !v.startsWith('https://')) {
                el.removeAttribute(attr.name)
              } else {
                el.setAttribute('target', '_blank')
                el.setAttribute('rel', 'noreferrer')
              }
              continue
            }
            if (name !== 'style' && name !== 'href' && name !== 'target' && name !== 'rel') {
              el.removeAttribute(attr.name)
            }
          }
          walk(el)
        }
      }
    }
    walk(doc.body)
    return doc.body.innerHTML
  } catch {
    return ''
  }
}

async function syncWindowHeight() {
  window.clearTimeout(hideTimer)
  if (items.value.length === 0) {
    hideTimer = window.setTimeout(() => {
      if (items.value.length === 0) {
        void ipc.setNotifyWindowHeight(0)
      }
    }, 180)
    return
  }
  await nextTick()
  const h = stackEl.value?.scrollHeight ?? 0
  if (h > 0) {
    void ipc.setNotifyWindowHeight(Math.ceil(h + 6))
  }
}

function upsertNotification(notif: DispatchedNotification, playAudio = true) {
  window.clearTimeout(hideTimer)
  const dur = notif.durationMs > 0 ? Math.max(1200, notif.durationMs) : 0
  const idx = items.value.findIndex((x) => x.notif.id === notif.id)
  const nextEntry: NotifyCardState = {
    notif,
    remainingMs: dur,
    totalMs: dur,
    paused: false,
    imageFailed: false,
  }
  if (idx >= 0) {
    items.value[idx] = nextEntry
  } else {
    items.value.push(nextEntry)
    if (items.value.length > 6) {
      items.value.shift()
    }
  }
  if (playAudio) {
    playNotifySound(notif.sound)
  }
  void syncWindowHeight()
}

function removeNotification(id: string, notifyBackend = true) {
  const before = items.value.length
  items.value = items.value.filter((x) => x.notif.id !== id)
  if (notifyBackend && items.value.length !== before) {
    void ipc.notifyItemClosed(id)
  }
  void syncWindowHeight()
}

function onActionClick(item: NotifyCardState, action: NotificationAction) {
  void ipc.notifyActionClicked(
    item.notif.id,
    item.notif.pluginId,
    item.notif.cardId,
    action.id,
  )
  removeNotification(item.notif.id, false)
}

function toneMeta(tone: DispatchedNotification['tone']) {
  if (tone === 'success') {
    return {
      icon: CheckCircle2,
      accent: 'text-[var(--sp-success)]',
      bar: 'bg-[var(--sp-success)]',
      ring: 'border-[var(--sp-success)]/30',
    }
  }
  if (tone === 'warning') {
    return {
      icon: AlertTriangle,
      accent: 'text-[var(--sp-warning)]',
      bar: 'bg-[var(--sp-warning)]',
      ring: 'border-[var(--sp-warning)]/35',
    }
  }
  if (tone === 'danger') {
    return {
      icon: XCircle,
      accent: 'text-[var(--sp-danger)]',
      bar: 'bg-[var(--sp-danger)]',
      ring: 'border-[var(--sp-danger)]/35',
    }
  }
  return {
    icon: Bell,
    accent: 'text-[var(--sp-accent)]',
    bar: 'bg-[var(--sp-accent)]',
    ring: 'border-[var(--sp-drawer-border)]',
  }
}

watch(
  () => items.value.length,
  () => {
    void syncWindowHeight()
  },
)

onMounted(async () => {
  await store.init()

  const pending = await ipc.listActiveNotifications()
  for (const n of pending) {
    upsertNotification(n, false)
  }

  unlistenPush = await ipc.onNotifyPush((notif) => {
    upsertNotification(notif, true)
  })
  unlistenDismiss = await ipc.onNotifyDismiss((id) => {
    removeNotification(id, false)
  })

  if (stackEl.value) {
    resizeObserver = new ResizeObserver(() => {
      void syncWindowHeight()
    })
    resizeObserver.observe(stackEl.value)
  }

  lastTickAt.value = Date.now()
  tickTimer = window.setInterval(() => {
    const now = Date.now()
    const dt = now - lastTickAt.value
    lastTickAt.value = now
    const expired: string[] = []
    for (const item of items.value) {
      if (item.totalMs > 0 && !item.paused) {
        item.remainingMs = Math.max(0, item.remainingMs - dt)
        if (item.remainingMs <= 0) {
          expired.push(item.notif.id)
        }
      }
    }
    if (expired.length > 0) {
      for (const id of expired) {
        removeNotification(id, true)
      }
    }
  }, 80)
})

onBeforeUnmount(() => {
  window.clearInterval(tickTimer)
  window.clearTimeout(hideTimer)
  resizeObserver?.disconnect()
  unlistenPush?.()
  unlistenDismiss?.()
  if (audioCtx) {
    void audioCtx.close()
    audioCtx = null
  }
  store.dispose()
})
</script>

<template>
  <div
    class="flex h-full w-full flex-col justify-end bg-transparent px-1"
    :class="isTopAnchor ? 'justify-start pt-0.5' : 'justify-end pb-0.5'"
  >
    <div ref="stackEl" class="flex flex-col gap-2">
      <TransitionGroup
        enter-active-class="transition duration-200 ease-out"
        enter-from-class="opacity-0 translate-y-2 scale-[0.97]"
        enter-to-class="opacity-100 translate-y-0 scale-100"
        leave-active-class="transition duration-150 ease-in"
        leave-from-class="opacity-100 scale-100"
        leave-to-class="opacity-0 scale-[0.96]"
      >
        <div
          v-for="item in orderedItems"
          :key="item.notif.id"
          class="sp-popover-surface relative overflow-hidden rounded-[14px] border p-3.5 text-[var(--sp-text-primary)] transition-shadow"
          :class="toneMeta(item.notif.tone).ring"
          @mouseenter="item.paused = true"
          @mouseleave="item.paused = false"
        >
          <!-- 左侧状态指示竖条 -->
          <span
            class="absolute inset-y-2.5 left-1 w-[3px] rounded-full opacity-90"
            :class="toneMeta(item.notif.tone).bar"
          />

          <div class="pl-2 space-y-2">
            <!-- 头部：图标 + 标题 + 来源 + 关闭 -->
            <div class="flex items-start gap-2.5">
              <div class="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center overflow-hidden rounded-[8px] bg-[var(--sp-surface-subtle)]">
                <img
                  v-if="item.notif.iconUrl && !item.imageFailed"
                  :src="item.notif.iconUrl"
                  alt=""
                  class="h-full w-full object-cover"
                  draggable="false"
                  @error="item.imageFailed = true"
                />
                <component
                  :is="toneMeta(item.notif.tone).icon || Info"
                  v-else
                  class="h-4 w-4"
                  :class="toneMeta(item.notif.tone).accent"
                />
              </div>

              <div class="min-w-0 flex-1">
                <div class="flex items-center justify-between gap-2">
                  <div class="truncate text-[13px] font-semibold leading-snug text-[var(--sp-text-primary)]">
                    {{ item.notif.title }}
                  </div>
                  <button
                    type="button"
                    aria-label="关闭通知"
                    class="flex h-5 w-5 shrink-0 items-center justify-center rounded-md text-[var(--sp-text-muted)] transition-colors hover:bg-[var(--sp-surface-subtle-hover)] hover:text-[var(--sp-text-primary)] cursor-pointer"
                    @click="removeNotification(item.notif.id, true)"
                  >
                    <X class="h-3.5 w-3.5" />
                  </button>
                </div>
                <div
                  v-if="item.notif.subtitle"
                  class="truncate text-[10.5px] font-medium text-[var(--sp-text-muted)]"
                >
                  {{ item.notif.subtitle }}
                </div>
              </div>
            </div>

            <!-- 徽章标签组 -->
            <div v-if="item.notif.badges.length > 0" class="flex flex-wrap gap-1">
              <span
                v-for="(badge, idx) in item.notif.badges"
                :key="idx"
                class="inline-flex items-center rounded-md border px-1.5 py-[1px] text-[10px] font-medium"
                :style="
                  badge.color
                    ? {
                        borderColor: `${badge.color}55`,
                        backgroundColor: `${badge.color}22`,
                        color: 'var(--sp-text-primary)',
                      }
                    : undefined
                "
                :class="
                  !badge.color
                    ? 'border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] text-[var(--sp-text-secondary)]'
                    : ''
                "
              >
                {{ badge.label }}
              </span>
            </div>

            <!-- 正文说明 -->
            <p
              v-if="item.notif.body"
              class="whitespace-pre-wrap break-words text-[12px] leading-relaxed text-[var(--sp-text-secondary)]"
            >
              {{ item.notif.body }}
            </p>

            <!-- 自定义安全富文本块 -->
            <div
              v-if="item.notif.richHtml"
              class="max-h-24 overflow-y-auto rounded-[8px] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2.5 py-1.5 text-[11.5px] leading-relaxed text-[var(--sp-text-primary)]"
              v-html="sanitizeNotifyHtml(item.notif.richHtml)"
            />

            <!-- 键值对字段网格 -->
            <div
              v-if="item.notif.fields.length > 0"
              class="grid grid-cols-2 gap-x-3 gap-y-1 rounded-[8px] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2.5 py-1.5"
            >
              <div
                v-for="(field, idx) in item.notif.fields"
                :key="idx"
                class="min-w-0 flex items-center justify-between gap-1.5 text-[11px]"
              >
                <span class="truncate text-[var(--sp-text-muted)]">{{ field.label }}</span>
                <span class="truncate font-medium tabular-nums text-[var(--sp-text-primary)]">
                  {{ field.value }}
                </span>
              </div>
            </div>

            <!-- 进度条 -->
            <div v-if="item.notif.progress !== null" class="space-y-1">
              <div class="flex items-center justify-between text-[10.5px] text-[var(--sp-text-muted)]">
                <span>当前进度</span>
                <span class="tabular-nums font-medium text-[var(--sp-text-secondary)]">
                  {{ Math.round(item.notif.progress) }}%
                </span>
              </div>
              <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--sp-surface-subtle)]">
                <div
                  class="h-full rounded-full transition-all duration-200"
                  :class="toneMeta(item.notif.tone).bar"
                  :style="{ width: `${Math.max(0, Math.min(100, item.notif.progress))}%` }"
                />
              </div>
            </div>

            <!-- 大图预览 -->
            <div
              v-if="item.notif.imageUrl"
              class="overflow-hidden rounded-[9px] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)]"
            >
              <img
                :src="item.notif.imageUrl"
                alt=""
                class="max-h-36 w-full object-contain"
                draggable="false"
                @load="syncWindowHeight()"
              />
            </div>

            <!-- 交互操作按钮 -->
            <div v-if="item.notif.actions.length > 0" class="flex flex-wrap justify-end gap-1.5 pt-0.5">
              <button
                v-for="act in item.notif.actions"
                :key="act.id"
                type="button"
                class="rounded-[7px] px-2.5 py-1 text-[11px] font-medium transition-colors cursor-pointer"
                :class="
                  act.danger
                    ? 'bg-[var(--sp-danger-soft)] text-[var(--sp-danger)] hover:brightness-110'
                    : act.primary
                      ? 'bg-[var(--sp-accent)] text-white hover:brightness-110'
                      : 'border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle-hover)]'
                "
                @click="onActionClick(item, act)"
              >
                {{ act.label }}
              </button>
            </div>
          </div>

          <!-- 底部倒计时细线（悬停自动暂停） -->
          <div
            v-if="item.totalMs > 0"
            class="absolute inset-x-0 bottom-0 h-[2px] bg-transparent"
          >
            <div
              class="h-full opacity-55 transition-[width] duration-75"
              :class="toneMeta(item.notif.tone).bar"
              :style="{ width: `${(item.remainingMs / item.totalMs) * 100}%` }"
            />
          </div>
        </div>
      </TransitionGroup>
    </div>
  </div>
</template>
