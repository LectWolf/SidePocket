<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  Copy,
  FileText,
  Film,
  Image as ImageIcon,
  Maximize2,
  Minimize2,
  Minus,
  Music,
  Pause,
  Play,
  RotateCcw,
  RotateCw,
  Volume2,
  VolumeX,
  X,
  ZoomIn,
  ZoomOut,
} from 'lucide-vue-next'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import SpToastHost from '@/components/ui/SpToastHost.vue'
import { useToast } from '@/composables/useToast'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type { PluginPreviewPayload } from '@/types/app'

const store = useAppStore()
const toast = useToast()
const currentWin = getCurrentWindow()

const payload = ref<PluginPreviewPayload | null>(null)
const isFullscreen = ref(false)

// 图片视图控制状态
const imgScale = ref(1)
const imgRotation = ref(0)
const imgOffsetX = ref(0)
const imgOffsetY = ref(0)
const imgFitMode = ref<'fit' | 'actual'>('fit')
const imgPanning = ref(false)
let panStartX = 0
let panStartY = 0
let panOriginX = 0
let panOriginY = 0

// 文本视图控制状态
const textFontSize = ref(14)
const textPlainOnly = ref(false)

// 视频 / 音频自定义播放器状态（零原生 controls）
const videoEl = ref<HTMLVideoElement | null>(null)
const audioEl = ref<HTMLAudioElement | null>(null)
const seekTrackEl = ref<HTMLElement | null>(null)
const volTrackEl = ref<HTMLElement | null>(null)
const mediaPlaying = ref(false)
const mediaMuted = ref(false)
const mediaVolume = ref(0.85)
const mediaCurrentTime = ref(0)
const mediaDuration = ref(0)
const mediaRate = ref(1)
const PLAYBACK_RATES = [0.5, 1, 1.25, 1.5, 2]
let scrubbingMode: 'seek' | 'vol' | null = null

let unlistenUpdate: (() => void) | null = null
let unlistenClosed: (() => void) | null = null

const activeMediaEl = computed<HTMLMediaElement | null>(() => {
  if (payload.value?.kind === 'video') return videoEl.value
  if (payload.value?.kind === 'audio') return audioEl.value
  return null
})

function resetViewerState(next: PluginPreviewPayload | null) {
  pauseMedia()
  imgScale.value = 1
  imgRotation.value = 0
  imgOffsetX.value = 0
  imgOffsetY.value = 0
  imgFitMode.value = 'fit'
  textPlainOnly.value = false
  mediaPlaying.value = false
  mediaCurrentTime.value = 0
  mediaDuration.value = 0
  mediaRate.value = 1
  payload.value = next
}

function pauseMedia() {
  try {
    videoEl.value?.pause()
    audioEl.value?.pause()
  } catch {
    // ignore
  }
  mediaPlaying.value = false
}

function formatClock(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return '0:00'
  const total = Math.floor(sec)
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  if (h > 0) {
    return `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
  }
  return `${m}:${String(s).padStart(2, '0')}`
}

const progressPercent = computed(() => {
  if (mediaDuration.value <= 0) return 0
  return Math.min(100, Math.max(0, (mediaCurrentTime.value / mediaDuration.value) * 100))
})

const volumePercent = computed(() =>
  mediaMuted.value ? 0 : Math.round(mediaVolume.value * 100),
)

function syncMediaVolumeToEl() {
  const el = activeMediaEl.value
  if (!el) return
  el.muted = mediaMuted.value
  el.volume = mediaVolume.value
  el.playbackRate = mediaRate.value
}

function toggleMediaPlay() {
  const el = activeMediaEl.value
  if (!el) return
  syncMediaVolumeToEl()
  if (el.paused) {
    void el.play().catch(() => {})
  } else {
    el.pause()
  }
}

function seekRelative(deltaSec: number) {
  const el = activeMediaEl.value
  if (!el) return
  const dur = Number.isFinite(el.duration) && el.duration > 0 ? el.duration : mediaDuration.value
  if (dur <= 0) return
  el.currentTime = Math.min(dur, Math.max(0, el.currentTime + deltaSec))
  mediaCurrentTime.value = el.currentTime
}

function cyclePlaybackRate() {
  const idx = PLAYBACK_RATES.indexOf(mediaRate.value)
  mediaRate.value = PLAYBACK_RATES[(idx + 1) % PLAYBACK_RATES.length]
  if (activeMediaEl.value) {
    activeMediaEl.value.playbackRate = mediaRate.value
  }
}

function toggleMute() {
  mediaMuted.value = !mediaMuted.value
  if (!mediaMuted.value && mediaVolume.value === 0) {
    mediaVolume.value = 0.8
  }
  syncMediaVolumeToEl()
}

function applySeekClientX(clientX: number) {
  const track = seekTrackEl.value
  const el = activeMediaEl.value
  if (!track || !el) return
  const dur = Number.isFinite(el.duration) && el.duration > 0 ? el.duration : 0
  if (dur <= 0) return
  const rect = track.getBoundingClientRect()
  const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / Math.max(1, rect.width)))
  el.currentTime = ratio * dur
  mediaCurrentTime.value = el.currentTime
}

function applyVolClientX(clientX: number) {
  const track = volTrackEl.value
  if (!track) return
  const rect = track.getBoundingClientRect()
  const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / Math.max(1, rect.width)))
  mediaMuted.value = ratio === 0
  mediaVolume.value = ratio
  syncMediaVolumeToEl()
}

function onSeekPointerDown(e: PointerEvent) {
  scrubbingMode = 'seek'
  applySeekClientX(e.clientX)
}

function onVolPointerDown(e: PointerEvent) {
  scrubbingMode = 'vol'
  applyVolClientX(e.clientX)
}

function onMediaLoadedMetadata(e: Event) {
  const el = e.target as HTMLMediaElement
  mediaDuration.value = Number.isFinite(el.duration) ? el.duration : 0
  syncMediaVolumeToEl()
}

function onMediaTimeUpdate(e: Event) {
  const el = e.target as HTMLMediaElement
  mediaCurrentTime.value = Number.isFinite(el.currentTime) ? el.currentTime : 0
  if (Number.isFinite(el.duration) && el.duration > 0) {
    mediaDuration.value = el.duration
  }
}

// 图片控制
function zoomImage(factor: number) {
  imgFitMode.value = 'actual'
  imgScale.value = Math.min(5, Math.max(0.25, Number((imgScale.value * factor).toFixed(2))))
}

function resetImageTransform() {
  imgFitMode.value = 'fit'
  imgScale.value = 1
  imgRotation.value = 0
  imgOffsetX.value = 0
  imgOffsetY.value = 0
}

function toggleImageFit() {
  if (imgFitMode.value === 'fit') {
    imgFitMode.value = 'actual'
    imgScale.value = 1
  } else {
    resetImageTransform()
  }
}

function onImageWheel(e: WheelEvent) {
  if (payload.value?.kind !== 'image') return
  e.preventDefault()
  zoomImage(e.deltaY < 0 ? 1.14 : 0.88)
}

function onImagePointerDown(e: PointerEvent) {
  if (e.button !== 0 || payload.value?.kind !== 'image') return
  imgPanning.value = true
  panStartX = e.clientX
  panStartY = e.clientY
  panOriginX = imgOffsetX.value
  panOriginY = imgOffsetY.value
}

function onWindowPointerMove(e: PointerEvent) {
  if (scrubbingMode === 'seek') {
    applySeekClientX(e.clientX)
    return
  }
  if (scrubbingMode === 'vol') {
    applyVolClientX(e.clientX)
    return
  }
  if (imgPanning.value) {
    imgOffsetX.value = panOriginX + (e.clientX - panStartX)
    imgOffsetY.value = panOriginY + (e.clientY - panStartY)
  }
}

function onWindowPointerUp() {
  scrubbingMode = null
  imgPanning.value = false
}

// 文本净化与统计
function sanitizePreviewHtml(rawHtml: string | null | undefined): string {
  if (!rawHtml) return ''
  try {
    const parser = new DOMParser()
    const doc = parser.parseFromString(rawHtml, 'text/html')
    doc
      .querySelectorAll('script, style, iframe, object, embed, link, meta, base')
      .forEach((el) => el.remove())
    const allowedStyleProps = new Set([
      'font-weight',
      'font-style',
      'text-decoration',
      'text-decoration-line',
    ])
    doc.body.querySelectorAll('*').forEach((el) => {
      for (const attr of Array.from(el.attributes)) {
        const name = attr.name.toLowerCase()
        if (name.startsWith('on')) {
          el.removeAttribute(attr.name)
        } else if (name === 'href' || name === 'src') {
          if (/^\s*(javascript|data:text\/html|vbscript):/i.test(attr.value)) {
            el.removeAttribute(attr.name)
          }
        } else if (name === 'style') {
          const kept = attr.value
            .split(';')
            .map((p) => p.trim())
            .filter((p) => {
              const idx = p.indexOf(':')
              return idx > 0 && allowedStyleProps.has(p.slice(0, idx).trim().toLowerCase())
            })
            .join('; ')
          if (kept) el.setAttribute('style', kept)
          else el.removeAttribute('style')
        } else if (name !== 'href' && name !== 'colspan' && name !== 'rowspan') {
          el.removeAttribute(attr.name)
        }
      }
    })
    return doc.body.innerHTML
  } catch {
    return ''
  }
}

const textStats = computed(() => {
  const t = payload.value?.text ?? ''
  const lines = t ? t.split(/\r?\n/).length : 0
  return `${t.length} 字 · ${lines} 行`
})

async function handleCopyContent() {
  const cur = payload.value
  if (!cur) return
  try {
    if (cur.kind === 'text') {
      const html = !textPlainOnly.value && cur.html ? cur.html : undefined
      await ipc.copyTextToClipboard(cur.text || '', html)
      toast.show(html ? '已复制富文本到剪贴板' : '已复制文本到剪贴板', 'success')
      return
    }
    if (cur.kind === 'image' && cur.filePath) {
      if (cur.mime === 'image/png' || cur.mime === 'image/apng') {
        await ipc.copyImageFileToClipboard(cur.filePath)
      } else if (cur.mediaUrl) {
        try {
          const img = new Image()
          img.crossOrigin = 'anonymous'
          await new Promise((resolve, reject) => {
            img.onload = resolve
            img.onerror = reject
            img.src = cur.mediaUrl!
          })
          const canvas = document.createElement('canvas')
          canvas.width = img.naturalWidth || 1
          canvas.height = img.naturalHeight || 1
          const ctx = canvas.getContext('2d')
          if (!ctx) throw new Error('no ctx')
          ctx.drawImage(img, 0, 0)
          const blob = await new Promise<Blob>((resolve, reject) =>
            canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('no blob'))), 'image/png'),
          )
          await ipc.copyImageBytesToClipboard(await blob.arrayBuffer(), cur.filePath)
        } catch {
          await ipc.copyFilesToClipboard([cur.filePath])
        }
      }
      toast.show('已复制图片到剪贴板', 'success')
      return
    }
    if (cur.filePath) {
      await ipc.copyFilesToClipboard([cur.filePath])
      toast.show('已复制文件到剪贴板', 'success')
    }
  } catch (err) {
    toast.show(`复制失败: ${String(err)}`, 'danger')
  }
}

async function toggleFullscreen() {
  try {
    isFullscreen.value = await ipc.setPreviewFullscreen(!isFullscreen.value)
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function closePreview() {
  pauseMedia()
  isFullscreen.value = false
  await ipc.closePreviewWindow()
}

async function minimizeWindow() {
  await currentWin.minimize()
}

function handleKeydown(e: KeyboardEvent) {
  const lower = e.key.toLowerCase()
  if (e.key === 'Escape') {
    e.preventDefault()
    if (isFullscreen.value) {
      void toggleFullscreen()
    } else {
      void closePreview()
    }
    return
  }
  if (e.key === 'F11' || (lower === 'f' && payload.value?.kind !== 'text')) {
    e.preventDefault()
    void toggleFullscreen()
    return
  }
  if (payload.value?.kind === 'video' || payload.value?.kind === 'audio') {
    if (e.key === ' ') {
      e.preventDefault()
      toggleMediaPlay()
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault()
      seekRelative(-5)
    } else if (e.key === 'ArrowRight') {
      e.preventDefault()
      seekRelative(5)
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      mediaMuted.value = false
      mediaVolume.value = Math.min(1, Number((mediaVolume.value + 0.1).toFixed(2)))
      syncMediaVolumeToEl()
    } else if (e.key === 'ArrowDown') {
      e.preventDefault()
      mediaVolume.value = Math.max(0, Number((mediaVolume.value - 0.1).toFixed(2)))
      if (mediaVolume.value === 0) mediaMuted.value = true
      syncMediaVolumeToEl()
    } else if (lower === 'm') {
      e.preventDefault()
      toggleMute()
    }
  }
}

watch(
  () => payload.value,
  () => {
    void currentWin.isFullscreen().then((fs) => {
      isFullscreen.value = fs
    })
  },
)

onMounted(async () => {
  await store.init()
  resetViewerState(await ipc.getPreviewPayload())
  isFullscreen.value = await currentWin.isFullscreen().catch(() => false)

  unlistenUpdate = await ipc.onPreviewUpdate((next) => {
    resetViewerState(next)
  })
  unlistenClosed = await ipc.onPreviewClosed(() => {
    pauseMedia()
    isFullscreen.value = false
  })

  window.addEventListener('pointermove', onWindowPointerMove)
  window.addEventListener('pointerup', onWindowPointerUp)
  window.addEventListener('pointercancel', onWindowPointerUp)
  window.addEventListener('keydown', handleKeydown)
})

onBeforeUnmount(() => {
  pauseMedia()
  unlistenUpdate?.()
  unlistenClosed?.()
  window.removeEventListener('pointermove', onWindowPointerMove)
  window.removeEventListener('pointerup', onWindowPointerUp)
  window.removeEventListener('pointercancel', onWindowPointerUp)
  window.removeEventListener('keydown', handleKeydown)
  store.dispose()
})
</script>

<template>
  <div
    class="flex h-full w-full flex-col overflow-hidden"
    :class="
      isFullscreen
        ? payload?.kind === 'text'
          ? 'bg-[var(--sp-drawer-panel-bg)]'
          : 'bg-[#0b0d12]'
        : 'bg-[var(--sp-drawer-bg)]'
    "
  >
    <!-- 顶部标题栏（可拖拽移动 / 双击切换全屏） -->
    <header
      data-tauri-drag-region
      class="flex h-11 shrink-0 items-center justify-between border-b border-[var(--sp-card-border)] px-4"
      @dblclick="toggleFullscreen"
    >
      <div data-tauri-drag-region class="flex min-w-0 items-center gap-2.5">
        <ImageIcon v-if="payload?.kind === 'image'" class="h-4 w-4 shrink-0 text-[var(--sp-accent)]" />
        <Film v-else-if="payload?.kind === 'video'" class="h-4 w-4 shrink-0 text-[var(--sp-accent)]" />
        <Music v-else-if="payload?.kind === 'audio'" class="h-4 w-4 shrink-0 text-[var(--sp-accent)]" />
        <FileText v-else class="h-4 w-4 shrink-0 text-[var(--sp-accent)]" />
        <span
          data-tauri-drag-region
          class="truncate text-[13.5px] font-semibold text-[var(--sp-text-primary)]"
        >
          {{ payload?.title || '内容预览' }}
        </span>
        <span
          v-if="payload?.subtitle"
          data-tauri-drag-region
          class="shrink-0 rounded-full bg-[var(--sp-surface-subtle)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--sp-text-muted)]"
        >
          {{ payload.subtitle }}
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-1" @dblclick.stop>
        <SpIconButton label="复制内容" @click="handleCopyContent">
          <Copy class="h-3.5 w-3.5" />
        </SpIconButton>
        <SpIconButton
          :label="isFullscreen ? '退出全屏 (Esc / F11)' : '全屏查看 (F11)'"
          :active="isFullscreen"
          @click="toggleFullscreen"
        >
          <Minimize2 v-if="isFullscreen" class="h-3.5 w-3.5" />
          <Maximize2 v-else class="h-3.5 w-3.5" />
        </SpIconButton>
        <SpIconButton v-if="!isFullscreen" label="最小化" @click="minimizeWindow">
          <Minus class="h-3.5 w-3.5" />
        </SpIconButton>
        <SpIconButton label="关闭预览" danger @click="closePreview">
          <X class="h-3.5 w-3.5" />
        </SpIconButton>
      </div>
    </header>

    <!-- 主内容区域 -->
    <main class="relative flex min-h-0 flex-1 flex-col overflow-hidden">
      <!-- 图片 / 动图 -->
      <template v-if="payload?.kind === 'image' && payload.mediaUrl">
        <div
          class="relative flex flex-1 items-center justify-center overflow-hidden p-4 select-none"
          :class="imgPanning ? 'cursor-grabbing' : 'cursor-grab'"
          @wheel="onImageWheel"
          @pointerdown="onImagePointerDown"
          @dblclick="toggleImageFit"
        >
          <img
            :src="payload.mediaUrl"
            alt=""
            draggable="false"
            class="transition-transform duration-75"
            :class="imgFitMode === 'fit' ? 'max-h-full max-w-full object-contain' : 'max-h-none max-w-none'"
            :style="{
              transform: `translate3d(${imgOffsetX}px, ${imgOffsetY}px, 0) scale(${imgScale}) rotate(${imgRotation}deg)`,
            }"
          />

          <div
            class="sp-popover-surface absolute bottom-4 left-1/2 flex -translate-x-1/2 items-center gap-1 rounded-full px-2.5 py-1 text-xs"
            @pointerdown.stop
            @dblclick.stop
          >
            <SpIconButton label="缩小" @click="zoomImage(0.85)">
              <ZoomOut class="h-3.5 w-3.5" />
            </SpIconButton>
            <button
              type="button"
              class="min-w-[46px] rounded px-1.5 py-0.5 text-center text-[11px] font-medium tabular-nums text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle)] cursor-pointer"
              @click="toggleImageFit"
            >
              {{ imgFitMode === 'fit' && imgScale === 1 ? '适应' : `${Math.round(imgScale * 100)}%` }}
            </button>
            <SpIconButton label="放大" @click="zoomImage(1.18)">
              <ZoomIn class="h-3.5 w-3.5" />
            </SpIconButton>
            <span class="mx-1 h-3.5 w-[1px] bg-[var(--sp-card-border)]" />
            <SpIconButton label="顺时针旋转 90°" @click="imgRotation = (imgRotation + 90) % 360">
              <RotateCw class="h-3.5 w-3.5" />
            </SpIconButton>
            <SpIconButton label="重置视图" @click="resetImageTransform">
              <RotateCcw class="h-3.5 w-3.5" />
            </SpIconButton>
          </div>
        </div>
      </template>

      <!-- 视频（纯自绘控制栏，无原生 controls） -->
      <template v-else-if="payload?.kind === 'video' && payload.mediaUrl">
        <div class="flex min-h-0 flex-1 flex-col items-center justify-center bg-black/80 p-3">
          <div class="relative flex min-h-0 w-full flex-1 items-center justify-center overflow-hidden">
            <video
              ref="videoEl"
              :src="payload.mediaUrl"
              autoplay
              playsinline
              class="max-h-full max-w-full cursor-pointer rounded-lg"
              @click="toggleMediaPlay"
              @dblclick="toggleFullscreen"
              @loadedmetadata="onMediaLoadedMetadata"
              @timeupdate="onMediaTimeUpdate"
              @play="mediaPlaying = true"
              @pause="mediaPlaying = false"
              @ended="mediaPlaying = false"
            />
          </div>

          <div class="sp-popover-surface mt-2.5 flex w-full max-w-[760px] items-center gap-2.5 rounded-[12px] px-3 py-2">
            <SpIconButton :label="mediaPlaying ? '暂停 (Space)' : '播放 (Space)'" @click="toggleMediaPlay">
              <Pause v-if="mediaPlaying" class="h-4 w-4" />
              <Play v-else class="h-4 w-4" />
            </SpIconButton>

            <div
              ref="seekTrackEl"
              class="relative flex h-4 flex-1 cursor-pointer items-center"
              @pointerdown="onSeekPointerDown"
            >
              <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--sp-card-border)]">
                <div
                  class="h-full rounded-full bg-[var(--sp-accent)]"
                  :style="{ width: `${progressPercent}%` }"
                />
              </div>
            </div>

            <span class="shrink-0 text-[11px] font-medium tabular-nums text-[var(--sp-text-secondary)]">
              {{ formatClock(mediaCurrentTime) }} / {{ formatClock(mediaDuration) }}
            </span>

            <button
              type="button"
              class="shrink-0 rounded-md border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-1.5 py-0.5 text-[10.5px] font-semibold tabular-nums text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle-hover)] cursor-pointer"
              title="切换倍速"
              @click="cyclePlaybackRate"
            >
              {{ mediaRate }}x
            </button>

            <SpIconButton :label="mediaMuted ? '取消静音 (M)' : '静音 (M)'" @click="toggleMute">
              <VolumeX v-if="mediaMuted || mediaVolume === 0" class="h-3.5 w-3.5" />
              <Volume2 v-else class="h-3.5 w-3.5" />
            </SpIconButton>

            <div
              ref="volTrackEl"
              class="relative flex h-4 w-16 shrink-0 cursor-pointer items-center"
              @pointerdown="onVolPointerDown"
            >
              <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--sp-card-border)]">
                <div
                  class="h-full rounded-full bg-[var(--sp-accent)]"
                  :style="{ width: `${volumePercent}%` }"
                />
              </div>
            </div>

            <SpIconButton
              :label="isFullscreen ? '退出全屏' : '全屏播放'"
              :active="isFullscreen"
              @click="toggleFullscreen"
            >
              <Minimize2 v-if="isFullscreen" class="h-3.5 w-3.5" />
              <Maximize2 v-else class="h-3.5 w-3.5" />
            </SpIconButton>
          </div>
        </div>
      </template>

      <!-- 音频（纯自绘控制栏，无原生 controls） -->
      <template v-else-if="payload?.kind === 'audio' && payload.mediaUrl">
        <div class="flex flex-1 items-center justify-center p-6">
          <audio
            ref="audioEl"
            :src="payload.mediaUrl"
            autoplay
            class="hidden"
            @loadedmetadata="onMediaLoadedMetadata"
            @timeupdate="onMediaTimeUpdate"
            @play="mediaPlaying = true"
            @pause="mediaPlaying = false"
            @ended="mediaPlaying = false"
          />

          <div class="sp-glass-card w-full max-w-[520px] space-y-4 rounded-[16px] p-6">
            <div class="flex items-center gap-3.5">
              <div class="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)]">
                <Music class="h-6 w-6" />
              </div>
              <div class="min-w-0 flex-1">
                <div class="truncate text-sm font-semibold text-[var(--sp-text-primary)]">
                  {{ payload.title }}
                </div>
                <div class="mt-0.5 text-xs text-[var(--sp-text-muted)]">
                  {{ payload.subtitle || '音频播放' }}
                </div>
              </div>
            </div>

            <div class="flex items-center gap-2.5">
              <SpIconButton :label="mediaPlaying ? '暂停' : '播放'" @click="toggleMediaPlay">
                <Pause v-if="mediaPlaying" class="h-4 w-4" />
                <Play v-else class="h-4 w-4" />
              </SpIconButton>

              <div
                ref="seekTrackEl"
                class="relative flex h-4 flex-1 cursor-pointer items-center"
                @pointerdown="onSeekPointerDown"
              >
                <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--sp-card-border)]">
                  <div
                    class="h-full rounded-full bg-[var(--sp-accent)]"
                    :style="{ width: `${progressPercent}%` }"
                  />
                </div>
              </div>

              <span class="shrink-0 text-[11px] font-medium tabular-nums text-[var(--sp-text-secondary)]">
                {{ formatClock(mediaCurrentTime) }} / {{ formatClock(mediaDuration) }}
              </span>

              <SpIconButton :label="mediaMuted ? '取消静音' : '静音'" @click="toggleMute">
                <VolumeX v-if="mediaMuted || mediaVolume === 0" class="h-3.5 w-3.5" />
                <Volume2 v-else class="h-3.5 w-3.5" />
              </SpIconButton>

              <div
                ref="volTrackEl"
                class="relative flex h-4 w-16 shrink-0 cursor-pointer items-center"
                @pointerdown="onVolPointerDown"
              >
                <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--sp-card-border)]">
                  <div
                    class="h-full rounded-full bg-[var(--sp-accent)]"
                    :style="{ width: `${volumePercent}%` }"
                  />
                </div>
              </div>
            </div>
          </div>
        </div>
      </template>

      <!-- 文本 / 富文本 -->
      <template v-else-if="payload?.kind === 'text'">
        <div class="flex items-center justify-between border-b border-[var(--sp-card-border)] px-4 py-2 text-xs">
          <span class="text-[var(--sp-text-muted)]">{{ textStats }}</span>
          <div class="flex items-center gap-1.5">
            <button
              v-if="payload.html"
              type="button"
              class="rounded-md border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2 py-0.5 text-[11px] text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle-hover)] cursor-pointer"
              @click="textPlainOnly = !textPlainOnly"
            >
              {{ textPlainOnly ? '查看富文本' : '查看纯文本' }}
            </button>
            <button
              type="button"
              class="rounded-md border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2 py-0.5 text-[11px] text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle-hover)] cursor-pointer"
              @click="textFontSize = Math.max(12, textFontSize - 2)"
            >
              A-
            </button>
            <button
              type="button"
              class="rounded-md border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2 py-0.5 text-[11px] tabular-nums text-[var(--sp-text-secondary)] hover:bg-[var(--sp-surface-subtle-hover)] cursor-pointer"
              @click="textFontSize = 14"
            >
              {{ textFontSize }}px
            </button>
            <button
              type="button"
              class="rounded-md border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-2 py-0.5 text-[11px] text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle-hover)] cursor-pointer"
              @click="textFontSize = Math.min(28, textFontSize + 2)"
            >
              A+
            </button>
          </div>
        </div>

        <SpScrollArea>
          <div class="p-6">
            <div
              v-if="payload.html && !textPlainOnly"
              class="select-text break-words leading-relaxed text-[var(--sp-text-primary)]"
              :style="{ fontSize: `${textFontSize}px` }"
              v-html="sanitizePreviewHtml(payload.html)"
            />
            <pre
              v-else
              class="select-text whitespace-pre-wrap break-words font-sans leading-relaxed text-[var(--sp-text-primary)]"
              :style="{ fontSize: `${textFontSize}px` }"
            >{{ payload.text || '' }}</pre>
          </div>
        </SpScrollArea>
      </template>

      <div
        v-else
        class="flex flex-1 items-center justify-center text-xs text-[var(--sp-text-muted)]"
      >
        暂无可预览的内容
      </div>
    </main>

    <SpToastHost />
  </div>
</template>
