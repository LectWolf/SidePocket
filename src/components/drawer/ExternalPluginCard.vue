<script setup lang="ts">
import { AlertTriangle, Ban, RefreshCw } from 'lucide-vue-next'
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import SpButton from '@/components/ui/SpButton.vue'
import { useToast } from '@/composables/useToast'
import { loadPluginCached, createCardSdk, type PluginModule } from '@/plugins/sdk'
import { ipc } from '@/services/ipc'
import type {
  CardInstance,
  EffectiveTheme,
  PluginContextMenuItem,
  PluginDragStartPayload,
  PluginFormModalOptions,
  PluginNotifyActionEvent,
  RichDropPayload,
} from '@/types/app'

const props = defineProps<{
  card: CardInstance
  theme: EffectiveTheme
  disabled?: boolean
  visible?: boolean
  registerDropHandler?: (
    cardId: string,
    handler: ((payload: RichDropPayload) => void | Promise<void>) | null,
  ) => void
  registerActionHandler?: (
    cardId: string,
    handler: ((actionId: string) => void | Promise<void>) | null,
  ) => void
  registerContextMenu?: (cardId: string, items: PluginContextMenuItem[] | null) => void
  openPopupMenu?: (
    x: number,
    y: number,
    items: PluginContextMenuItem[],
    onSelect: (actionId: string) => void | Promise<void>,
  ) => void
  openFormModal?: (options: PluginFormModalOptions) => Promise<Record<string, string> | null>
  registerSearchHandler?: (
    cardId: string,
    handler: ((itemId: string) => void | Promise<void>) | null,
  ) => void
  registerNotifyActionHandler?: (
    cardId: string,
    handler: ((ev: PluginNotifyActionEvent) => void | Promise<void>) | null,
  ) => void
}>()

const emit = defineEmits<{
  'plugin-drag-start': [cardId: string, payload: PluginDragStartPayload]
}>()

const toast = useToast()
const hostEl = ref<HTMLElement | null>(null)
const errorMessage = ref<string | null>(null)
const loading = ref(true)
const showLoadingHint = ref(false)

let shadowRoot: ShadowRoot | null = null
let activeMod: PluginModule | null = null
let loadingHintTimer: number | undefined
let themeListeners = new Set<(t: EffectiveTheme) => void>()
let configListeners = new Set<(cfg: Record<string, unknown>) => void>()
let visibilityListeners = new Set<(v: boolean) => void>()

async function cleanupActiveModule() {
  window.clearTimeout(loadingHintTimer)
  loadingHintTimer = undefined
  showLoadingHint.value = false
  themeListeners.clear()
  configListeners.clear()
  visibilityListeners.clear()
  props.registerDropHandler?.(props.card.id, null)
  props.registerActionHandler?.(props.card.id, null)
  props.registerContextMenu?.(props.card.id, null)
  props.registerSearchHandler?.(props.card.id, null)
  props.registerNotifyActionHandler?.(props.card.id, null)
  void ipc.pluginSearchSetItems(props.card.id, props.card.pluginId, []).catch(() => {})
  if (activeMod?.unmount) {
    try {
      await activeMod.unmount()
    } catch {
      // ignore unmount error from external code
    }
  }
  activeMod = null
  if (shadowRoot) {
    shadowRoot.innerHTML = ''
  }
}

async function mountPlugin() {
  await cleanupActiveModule()
  errorMessage.value = null

  if (props.disabled) {
    loading.value = false
    return
  }
  const host = hostEl.value
  if (!host) return

  loading.value = true
  showLoadingHint.value = false
  window.clearTimeout(loadingHintTimer)
  loadingHintTimer = window.setTimeout(() => {
    if (loading.value) {
      showLoadingHint.value = true
    }
  }, 280)
  try {
    const { bundle, mod } = await loadPluginCached(props.card.pluginId)

    if (!shadowRoot) {
      shadowRoot = host.attachShadow({ mode: 'open' })
    }
    shadowRoot.innerHTML = ''

    const styleEl = document.createElement('style')
    styleEl.textContent = `
      *, *::before, *::after { box-sizing: border-box; }
      :host { display: block; }
      ${bundle.cssCode}
    `
    const mountContainer = document.createElement('div')
    mountContainer.setAttribute('data-theme', props.theme)

    shadowRoot.appendChild(styleEl)
    shadowRoot.appendChild(mountContainer)

    const sdk = createCardSdk({
      cardId: props.card.id,
      pluginId: props.card.pluginId,
      permissions: bundle.manifest.permissions,
      getTheme: () => props.theme,
      subscribeTheme: (cb) => {
        themeListeners.add(cb)
        return () => themeListeners.delete(cb)
      },
      isVisible: () => props.visible ?? true,
      subscribeVisibility: (cb) => {
        visibilityListeners.add(cb)
        return () => visibilityListeners.delete(cb)
      },
      getConfig: () => props.card.config ?? {},
      subscribeConfig: (cb) => {
        configListeners.add(cb)
        return () => configListeners.delete(cb)
      },
      patchConfig: async (patch) => {
        const nextCfg = { ...(props.card.config ?? {}), ...patch }
        await ipc.updateCard(props.card.id, { config: nextCfg })
      },
      registerCardAction: (cb) => {
        props.registerActionHandler?.(props.card.id, cb)
        return () => {
          props.registerActionHandler?.(props.card.id, null)
        }
      },
      setContextMenuItems: (items) => {
        props.registerContextMenu?.(props.card.id, items)
      },
      openPopupMenu: (x, y, items, onSelect) => {
        props.openPopupMenu?.(x, y, items, onSelect)
      },
      openFormModal: (options) => {
        if (!props.openFormModal) return Promise.resolve(null)
        return props.openFormModal(options)
      },
      showToast: (msg, tone, durationMs, action) =>
        toast.show(msg, tone, durationMs, action),
      startDrag: (payload) => emit('plugin-drag-start', props.card.id, payload),
      registerExternalDrop: (handler) => {
        props.registerDropHandler?.(props.card.id, handler)
        return () => {
          props.registerDropHandler?.(props.card.id, null)
        }
      },
      registerSearchExecute: (cb) => {
        props.registerSearchHandler?.(props.card.id, cb)
        return () => {
          props.registerSearchHandler?.(props.card.id, null)
        }
      },
      registerNotifyAction: (cb) => {
        props.registerNotifyActionHandler?.(props.card.id, cb)
        return () => {
          props.registerNotifyActionHandler?.(props.card.id, null)
        }
      },
    })

    activeMod = mod
    await mod.mount(mountContainer, sdk)
  } catch (err) {
    await cleanupActiveModule()
    errorMessage.value = err instanceof Error ? err.message : String(err)
  } finally {
    window.clearTimeout(loadingHintTimer)
    loadingHintTimer = undefined
    loading.value = false
    showLoadingHint.value = false
  }
}

watch(
  () => props.theme,
  (nextTheme) => {
    const mountRoot = shadowRoot?.querySelector('div[data-theme]')
    if (mountRoot) {
      mountRoot.setAttribute('data-theme', nextTheme)
    }
    for (const cb of themeListeners) {
      try {
        cb(nextTheme)
      } catch {
        // ignore listener failure
      }
    }
  },
)

watch(
  () => props.card.config,
  (nextCfg) => {
    const cfg = nextCfg ?? {}
    for (const cb of configListeners) {
      try {
        cb(cfg)
      } catch {
        // ignore listener failure
      }
    }
  },
  { deep: true },
)

watch(
  () => props.visible ?? true,
  (nextVis) => {
    for (const cb of visibilityListeners) {
      try {
        cb(nextVis)
      } catch {
        // ignore listener failure
      }
    }
  },
)

watch(
  () => [props.card.pluginId, props.disabled],
  () => {
    void mountPlugin()
  },
)

onMounted(() => {
  void mountPlugin()
})

onBeforeUnmount(() => {
  void cleanupActiveModule()
})
</script>

<template>
  <!-- 禁用态提示 -->
  <div
    v-if="disabled"
    class="flex items-center gap-2 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-2.5 py-2.5 text-xs text-[var(--sp-text-muted)]"
  >
    <Ban class="h-3.5 w-3.5 shrink-0" />
    <span>插件「{{ card.pluginId }}」已停用，可在设置 → 插件管理中启用</span>
  </div>

  <!-- 错误边界降级卡片 -->
  <div
    v-else-if="errorMessage"
    class="space-y-2 rounded-[var(--sp-radius-control)] border border-[var(--sp-danger)]/30 bg-[var(--sp-danger-soft)] p-2.5 text-xs"
  >
    <div class="flex items-start gap-1.5 text-[var(--sp-danger)]">
      <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0" />
      <span class="min-w-0 flex-1 [overflow-wrap:anywhere] leading-relaxed">
        插件运行异常：{{ errorMessage }}
      </span>
    </div>
    <div class="flex justify-end">
      <SpButton size="sm" variant="secondary" @click="mountPlugin">
        <RefreshCw class="h-3 w-3" />
        <span>重新加载</span>
      </SpButton>
    </div>
  </div>

  <!-- Shadow DOM 隔离挂载容器 -->
  <div v-show="!disabled && !errorMessage" class="relative" :class="{ 'min-h-[36px]': loading }">
    <div
      v-if="showLoadingHint"
      class="py-2 text-center text-[11px] text-[var(--sp-text-muted)]"
    >
      正在加载插件...
    </div>
    <div ref="hostEl" class="w-full" />
  </div>
</template>
