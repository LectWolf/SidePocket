import { ipc } from '@/services/ipc'
import type {
  ClipboardImportResult,
  ClipboardPayload,
  EffectiveTheme,
  PluginDragStartPayload,
  PluginVaultFileInfo,
  RichDropPayload,
} from '@/types/app'

export interface ToastAction {
  label: string
  onClick: () => void | Promise<void>
}

export interface CardSDK {
  cardId: string
  pluginId: string
  storage: {
    get: <T = unknown>(key: string) => Promise<T | null>
    set: (key: string, value: unknown) => Promise<void>
    delete: (key: string) => Promise<void>
  }
  vault: {
    writeBase64: (fileName: string, base64Data: string) => Promise<string>
    readBase64: (fileName: string) => Promise<string>
    delete: (fileName: string) => Promise<void>
    importFile: (sourcePath: string) => Promise<PluginVaultFileInfo>
    fetchImageUrl: (url: string, referer?: string) => Promise<PluginVaultFileInfo>
    importClipboard: () => Promise<ClipboardImportResult>
    resolvePath: (fileName: string) => Promise<string>
    mediaUrl: (fileName: string) => string
    openFile: (fileName: string, revealInExplorer?: boolean) => Promise<void>
  }
  clipboard: {
    copyText: (text: string, html?: string) => Promise<void>
    copyFiles: (paths: string[]) => Promise<void>
    copyImage: (pngBase64: string, filePath?: string) => Promise<void>
    copyImageFile: (filePath: string) => Promise<void>
    copyImageBytes: (pngBytes: ArrayBuffer, filePath?: string) => Promise<void>
    read: () => Promise<ClipboardPayload>
  }
  drag: {
    start: (payload: PluginDragStartPayload) => void
    onExternalDrop: (handler: (payload: RichDropPayload) => void | Promise<void>) => () => void
  }
  toast: {
    show: (
      message: string,
      tone?: 'info' | 'success' | 'warning' | 'danger',
      durationMs?: number,
      action?: ToastAction,
    ) => void
  }
  getConfig: () => Record<string, unknown>
  onConfigChange: (cb: (config: Record<string, unknown>) => void) => () => void
  updateConfig: (patch: Record<string, unknown>) => Promise<void>
  onCardAction: (cb: (actionId: string) => void | Promise<void>) => () => void
  getTheme: () => EffectiveTheme
  onThemeChange: (cb: (theme: EffectiveTheme) => void) => () => void
}

export interface PluginModule {
  mount: (container: HTMLElement, sdk: CardSDK) => void | Promise<void>
  unmount?: () => void | Promise<void>
}

export function createCardSdk(opts: {
  cardId: string
  pluginId: string
  permissions: string[]
  getTheme: () => EffectiveTheme
  subscribeTheme: (cb: (theme: EffectiveTheme) => void) => () => void
  getConfig: () => Record<string, unknown>
  subscribeConfig: (cb: (config: Record<string, unknown>) => void) => () => void
  patchConfig: (patch: Record<string, unknown>) => Promise<void>
  registerCardAction: (cb: (actionId: string) => void | Promise<void>) => () => void
  showToast: (
    message: string,
    tone?: 'info' | 'success' | 'warning' | 'danger',
    durationMs?: number,
    action?: ToastAction,
  ) => void
  startDrag: (payload: PluginDragStartPayload) => void
  registerExternalDrop: (handler: (payload: RichDropPayload) => void | Promise<void>) => () => void
}): CardSDK {
  const hasPerm = (perm: string) => opts.permissions.includes(perm)
  const scopedKey = (key: string) => `${opts.cardId}::${key}`
  const scopedFileName = (fileName: string) => `${opts.cardId}_${fileName}`

  return {
    cardId: opts.cardId,
    pluginId: opts.pluginId,
    storage: {
      async get<T = unknown>(key: string): Promise<T | null> {
        if (!hasPerm('storage')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 storage 权限`)
        }
        const val = await ipc.pluginStorageGet(opts.pluginId, scopedKey(key))
        return (val as T | null) ?? null
      },
      async set(key: string, value: unknown): Promise<void> {
        if (!hasPerm('storage')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 storage 权限`)
        }
        await ipc.pluginStorageSet(opts.pluginId, scopedKey(key), value)
      },
      async delete(key: string): Promise<void> {
        if (!hasPerm('storage')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 storage 权限`)
        }
        await ipc.pluginStorageDelete(opts.pluginId, scopedKey(key))
      },
    },
    vault: {
      async writeBase64(fileName: string, base64Data: string): Promise<string> {
        if (!hasPerm('vault')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 vault 权限`)
        }
        return ipc.pluginVaultWriteBase64(opts.pluginId, scopedFileName(fileName), base64Data)
      },
      async readBase64(fileName: string): Promise<string> {
        if (!hasPerm('vault')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 vault 权限`)
        }
        try {
          return await ipc.pluginVaultReadBase64(opts.pluginId, fileName)
        } catch {
          return ipc.pluginVaultReadBase64(opts.pluginId, scopedFileName(fileName))
        }
      },
      async delete(fileName: string): Promise<void> {
        if (!hasPerm('vault')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 vault 权限`)
        }
        await Promise.all([
          ipc.pluginVaultDelete(opts.pluginId, fileName),
          ipc.pluginVaultDelete(opts.pluginId, scopedFileName(fileName)),
        ])
      },
      async importFile(sourcePath: string): Promise<PluginVaultFileInfo> {
        if (!hasPerm('vault')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 vault 权限`)
        }
        return ipc.pluginVaultImportFile(opts.pluginId, sourcePath)
      },
      async fetchImageUrl(url: string, referer?: string): Promise<PluginVaultFileInfo> {
        if (!hasPerm('vault')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 vault 权限`)
        }
        return ipc.pluginVaultFetchImageUrl(opts.pluginId, url, referer)
      },
      async importClipboard(): Promise<ClipboardImportResult> {
        if (!hasPerm('vault') || !hasPerm('clipboard')) {
          throw new Error(`插件 ${opts.pluginId} 需要 vault 与 clipboard 权限`)
        }
        return ipc.pluginVaultImportClipboard(opts.pluginId)
      },
      async resolvePath(fileName: string): Promise<string> {
        if (!hasPerm('vault')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 vault 权限`)
        }
        try {
          return await ipc.pluginVaultResolvePath(opts.pluginId, fileName)
        } catch {
          return ipc.pluginVaultResolvePath(opts.pluginId, scopedFileName(fileName))
        }
      },
      mediaUrl(fileName: string): string {
        return `http://spvault.localhost/${encodeURIComponent(opts.pluginId)}/${encodeURIComponent(fileName)}`
      },
      async openFile(fileName: string, revealInExplorer = false): Promise<void> {
        const fullPath = await this.resolvePath(fileName)
        if (revealInExplorer) {
          await ipc.revealInExplorer(fullPath)
        } else {
          await ipc.openFileEntry(fullPath, false, false)
        }
      },
    },
    clipboard: {
      async copyText(text: string, html?: string): Promise<void> {
        if (!hasPerm('clipboard')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 clipboard 权限`)
        }
        await ipc.copyTextToClipboard(text, html)
      },
      async copyFiles(paths: string[]): Promise<void> {
        if (!hasPerm('clipboard')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 clipboard 权限`)
        }
        await ipc.copyFilesToClipboard(paths)
      },
      async copyImage(pngBase64: string, filePath?: string): Promise<void> {
        if (!hasPerm('clipboard')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 clipboard 权限`)
        }
        await ipc.copyImageToClipboard(pngBase64, filePath)
      },
      async copyImageFile(filePath: string): Promise<void> {
        if (!hasPerm('clipboard')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 clipboard 权限`)
        }
        await ipc.copyImageFileToClipboard(filePath)
      },
      async copyImageBytes(pngBytes: ArrayBuffer, filePath?: string): Promise<void> {
        if (!hasPerm('clipboard')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 clipboard 权限`)
        }
        await ipc.copyImageBytesToClipboard(pngBytes, filePath)
      },
      async read(): Promise<ClipboardPayload> {
        if (!hasPerm('clipboard')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 clipboard 权限`)
        }
        return ipc.readClipboardPayload()
      },
    },
    drag: {
      start(payload: PluginDragStartPayload) {
        if (!hasPerm('drag')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 drag 权限`)
        }
        opts.startDrag(payload)
      },
      onExternalDrop(handler: (payload: RichDropPayload) => void | Promise<void>) {
        if (!hasPerm('drag')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 drag 权限`)
        }
        return opts.registerExternalDrop(handler)
      },
    },
    toast: {
      show(
        message: string,
        tone: 'info' | 'success' | 'warning' | 'danger' = 'info',
        durationMs?: number,
        action?: ToastAction,
      ) {
        if (!hasPerm('toast')) return
        opts.showToast(message, tone, durationMs, action)
      },
    },
    getConfig: opts.getConfig,
    onConfigChange: opts.subscribeConfig,
    updateConfig: opts.patchConfig,
    onCardAction: opts.registerCardAction,
    getTheme: opts.getTheme,
    onThemeChange: opts.subscribeTheme,
  }
}

export async function importPluginModule(jsCode: string): Promise<PluginModule> {
  const blob = new Blob([jsCode], { type: 'text/javascript;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  try {
    const raw = (await import(/* @vite-ignore */ url)) as {
      default?: PluginModule
      mount?: PluginModule['mount']
      unmount?: PluginModule['unmount']
    }
    const mod = raw.default ?? (raw as PluginModule)
    if (!mod || typeof mod.mount !== 'function') {
      throw new Error('插件入口必须导出包含 mount(container, sdk) 的对象')
    }
    return mod
  } finally {
    URL.revokeObjectURL(url)
  }
}
