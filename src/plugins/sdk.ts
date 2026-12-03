import { ipc } from '@/services/ipc'
import type { EffectiveTheme } from '@/types/app'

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
  }
  toast: {
    show: (message: string, tone?: 'info' | 'success' | 'warning' | 'danger') => void
  }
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
  showToast: (message: string, tone?: 'info' | 'success' | 'warning' | 'danger') => void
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
        return ipc.pluginVaultReadBase64(opts.pluginId, scopedFileName(fileName))
      },
      async delete(fileName: string): Promise<void> {
        if (!hasPerm('vault')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 vault 权限`)
        }
        await ipc.pluginVaultDelete(opts.pluginId, scopedFileName(fileName))
      },
    },
    toast: {
      show(message: string, tone: 'info' | 'success' | 'warning' | 'danger' = 'info') {
        if (!hasPerm('toast')) return
        opts.showToast(message, tone)
      },
    },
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
