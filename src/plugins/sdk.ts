import { ipc } from '@/services/ipc'
import type {
  ClipboardImportResult,
  ClipboardPayload,
  DnsRecordResult,
  EffectiveTheme,
  PluginBundle,
  PluginContextMenuItem,
  PluginDragStartPayload,
  PluginFormModalOptions,
  PluginFsEntry,
  PluginHttpRequest,
  PluginHttpResponse,
  PluginNotificationPayload,
  PluginNotifyActionEvent,
  PluginPreviewPayload,
  PluginSearchItemInput,
  PluginVaultFileInfo,
  RichDropPayload,
  ShellExecResult,
  TcpConnectResult,
  TcpReadResult,
  UdpExchangeResult,
} from '@/types/app'

function bytesToBase64(input: Uint8Array | ArrayBuffer | string): string {
  if (typeof input === 'string') return input
  const bytes = input instanceof ArrayBuffer ? new Uint8Array(input) : input
  let bin = ''
  const chunk = 0x8000
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk))
  }
  return btoa(bin)
}

export function base64ToBytes(b64: string): Uint8Array {
  if (!b64) return new Uint8Array(0)
  const bin = atob(b64)
  const out = new Uint8Array(bin.length)
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i)
  }
  return out
}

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
  net: {
    resolveDns: (name: string, recordType?: 'SRV' | 'A' | 'AAAA' | 'TXT') => Promise<DnsRecordResult[]>
    tcpConnect: (host: string, port: number, timeoutMs?: number) => Promise<TcpConnectResult>
    tcpWrite: (connId: number, data: Uint8Array | ArrayBuffer | string) => Promise<void>
    tcpRead: (
      connId: number,
      maxBytes?: number,
      timeoutMs?: number,
    ) => Promise<TcpReadResult & { bytes: Uint8Array }>
    tcpClose: (connId: number) => Promise<void>
    udpExchange: (
      host: string,
      port: number,
      data: Uint8Array | ArrayBuffer | string,
      timeoutMs?: number,
      maxBytes?: number,
    ) => Promise<UdpExchangeResult & { bytes: Uint8Array }>
    httpRequest: (options: PluginHttpRequest) => Promise<PluginHttpResponse>
  }
  shell: {
    exec: (
      program: string,
      args?: string[],
      options?: { cwd?: string; env?: Record<string, string>; timeoutMs?: number },
    ) => Promise<ShellExecResult>
    open: (target: string) => Promise<void>
  }
  fs: {
    readText: (path: string) => Promise<string>
    writeText: (path: string, content: string) => Promise<void>
    readDir: (path: string) => Promise<PluginFsEntry[]>
    exists: (path: string) => Promise<boolean>
  }
  contextMenu: {
    setItems: (items: PluginContextMenuItem[]) => void
    open: (
      x: number,
      y: number,
      items: PluginContextMenuItem[],
      onSelect: (actionId: string) => void | Promise<void>,
    ) => void
  }
  ui: {
    openForm: (options: PluginFormModalOptions) => Promise<Record<string, string> | null>
    openPreview: (payload: PluginPreviewPayload) => Promise<void>
  }
  toast: {
    show: (
      message: string,
      tone?: 'info' | 'success' | 'warning' | 'danger',
      durationMs?: number,
      action?: ToastAction,
    ) => void
  }
  search: {
    setItems: (items: PluginSearchItemInput[]) => Promise<void>
    onExecute: (cb: (itemId: string) => void | Promise<void>) => () => void
  }
  notify: {
    send: (payload: PluginNotificationPayload) => Promise<string>
    dismiss: (id: string) => Promise<void>
    onAction: (cb: (event: PluginNotifyActionEvent) => void | Promise<void>) => () => void
  }
  getConfig: () => Record<string, unknown>
  onConfigChange: (cb: (config: Record<string, unknown>) => void) => () => void
  updateConfig: (patch: Record<string, unknown>) => Promise<void>
  onCardAction: (cb: (actionId: string) => void | Promise<void>) => () => void
  getTheme: () => EffectiveTheme
  onThemeChange: (cb: (theme: EffectiveTheme) => void) => () => void
  isVisible: () => boolean
  onVisibilityChange: (cb: (visible: boolean) => void) => () => void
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
  isVisible: () => boolean
  subscribeVisibility: (cb: (visible: boolean) => void) => () => void
  getConfig: () => Record<string, unknown>
  subscribeConfig: (cb: (config: Record<string, unknown>) => void) => () => void
  patchConfig: (patch: Record<string, unknown>) => Promise<void>
  registerCardAction: (cb: (actionId: string) => void | Promise<void>) => () => void
  setContextMenuItems: (items: PluginContextMenuItem[]) => void
  openPopupMenu: (
    x: number,
    y: number,
    items: PluginContextMenuItem[],
    onSelect: (actionId: string) => void | Promise<void>,
  ) => void
  openFormModal: (options: PluginFormModalOptions) => Promise<Record<string, string> | null>
  showToast: (
    message: string,
    tone?: 'info' | 'success' | 'warning' | 'danger',
    durationMs?: number,
    action?: ToastAction,
  ) => void
  startDrag: (payload: PluginDragStartPayload) => void
  registerExternalDrop: (handler: (payload: RichDropPayload) => void | Promise<void>) => () => void
  registerSearchExecute?: (cb: (itemId: string) => void | Promise<void>) => () => void
  registerNotifyAction?: (cb: (event: PluginNotifyActionEvent) => void | Promise<void>) => () => void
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
    net: {
      async resolveDns(name: string, recordType: 'SRV' | 'A' | 'AAAA' | 'TXT' = 'A') {
        if (!hasPerm('net')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 net 权限`)
        }
        return ipc.pluginNetDnsQuery(opts.pluginId, name, recordType)
      },
      async tcpConnect(host: string, port: number, timeoutMs?: number) {
        if (!hasPerm('net')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 net 权限`)
        }
        return ipc.pluginNetTcpConnect(opts.pluginId, host, port, timeoutMs)
      },
      async tcpWrite(connId: number, data: Uint8Array | ArrayBuffer | string) {
        if (!hasPerm('net')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 net 权限`)
        }
        return ipc.pluginNetTcpWrite(opts.pluginId, connId, bytesToBase64(data))
      },
      async tcpRead(connId: number, maxBytes?: number, timeoutMs?: number) {
        if (!hasPerm('net')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 net 权限`)
        }
        const res = await ipc.pluginNetTcpRead(opts.pluginId, connId, maxBytes, timeoutMs)
        return {
          ...res,
          bytes: base64ToBytes(res.dataBase64),
        }
      },
      async tcpClose(connId: number) {
        if (!hasPerm('net')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 net 权限`)
        }
        return ipc.pluginNetTcpClose(opts.pluginId, connId)
      },
      async udpExchange(
        host: string,
        port: number,
        data: Uint8Array | ArrayBuffer | string,
        timeoutMs?: number,
        maxBytes?: number,
      ) {
        if (!hasPerm('net')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 net 权限`)
        }
        const res = await ipc.pluginNetUdpExchange(
          opts.pluginId,
          host,
          port,
          bytesToBase64(data),
          timeoutMs,
          maxBytes,
        )
        return {
          ...res,
          bytes: base64ToBytes(res.dataBase64),
        }
      },
      async httpRequest(options: PluginHttpRequest) {
        if (!hasPerm('net')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 net 权限`)
        }
        return ipc.pluginNetHttpRequest(opts.pluginId, options)
      },
    },
    shell: {
      async exec(
        program: string,
        args: string[] = [],
        options?: { cwd?: string; env?: Record<string, string>; timeoutMs?: number },
      ) {
        if (!hasPerm('shell')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 shell 权限`)
        }
        return ipc.pluginShellExec(
          opts.pluginId,
          program,
          args,
          options?.cwd,
          options?.env,
          options?.timeoutMs,
        )
      },
      async open(target: string) {
        if (!hasPerm('shell')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 shell 权限`)
        }
        return ipc.pluginShellOpen(opts.pluginId, target)
      },
    },
    fs: {
      async readText(path: string) {
        if (!hasPerm('fs')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 fs 权限`)
        }
        return ipc.pluginFsReadText(opts.pluginId, path)
      },
      async writeText(path: string, content: string) {
        if (!hasPerm('fs')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 fs 权限`)
        }
        return ipc.pluginFsWriteText(opts.pluginId, path, content)
      },
      async readDir(path: string) {
        if (!hasPerm('fs')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 fs 权限`)
        }
        return ipc.pluginFsReadDir(opts.pluginId, path)
      },
      async exists(path: string) {
        if (!hasPerm('fs')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 fs 权限`)
        }
        return ipc.pluginFsExists(opts.pluginId, path)
      },
    },
    contextMenu: {
      setItems(items: PluginContextMenuItem[]) {
        opts.setContextMenuItems(items)
      },
      open(
        x: number,
        y: number,
        items: PluginContextMenuItem[],
        onSelect: (actionId: string) => void | Promise<void>,
      ) {
        opts.openPopupMenu(x, y, items, onSelect)
      },
    },
    ui: {
      openForm(options: PluginFormModalOptions) {
        return opts.openFormModal(options)
      },
      async openPreview(payload: PluginPreviewPayload): Promise<void> {
        await ipc.openPreviewWindow(payload)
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
    search: {
      async setItems(items: PluginSearchItemInput[]): Promise<void> {
        await ipc.pluginSearchSetItems(opts.cardId, opts.pluginId, items)
      },
      onExecute(cb: (itemId: string) => void | Promise<void>): () => void {
        if (!opts.registerSearchExecute) return () => {}
        return opts.registerSearchExecute(cb)
      },
    },
    notify: {
      async send(payload: PluginNotificationPayload): Promise<string> {
        if (!hasPerm('notify')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 notify 权限`)
        }
        return ipc.pluginNotifySend(opts.pluginId, opts.cardId, payload)
      },
      async dismiss(id: string): Promise<void> {
        if (!hasPerm('notify')) {
          throw new Error(`插件 ${opts.pluginId} 未声明 notify 权限`)
        }
        return ipc.pluginNotifyDismiss(opts.pluginId, id)
      },
      onAction(cb: (event: PluginNotifyActionEvent) => void | Promise<void>): () => void {
        if (!opts.registerNotifyAction) return () => {}
        return opts.registerNotifyAction(cb)
      },
    },
    getConfig: opts.getConfig,
    onConfigChange: opts.subscribeConfig,
    updateConfig: opts.patchConfig,
    onCardAction: opts.registerCardAction,
    getTheme: opts.getTheme,
    onThemeChange: opts.subscribeTheme,
    isVisible: opts.isVisible,
    onVisibilityChange: opts.subscribeVisibility,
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

const bundleCache = new Map<string, PluginBundle>()
const moduleCache = new Map<string, PluginModule>()
const inflightLoads = new Map<string, Promise<{ bundle: PluginBundle; mod: PluginModule }>>()

export function clearPluginCache(pluginId?: string): void {
  if (pluginId) {
    bundleCache.delete(pluginId)
    moduleCache.delete(pluginId)
    inflightLoads.delete(pluginId)
  } else {
    bundleCache.clear()
    moduleCache.clear()
    inflightLoads.clear()
  }
}

export async function loadPluginCached(
  pluginId: string,
): Promise<{ bundle: PluginBundle; mod: PluginModule }> {
  const cachedBundle = bundleCache.get(pluginId)
  const cachedMod = moduleCache.get(pluginId)
  if (cachedBundle && cachedMod) {
    return { bundle: cachedBundle, mod: cachedMod }
  }

  const inflight = inflightLoads.get(pluginId)
  if (inflight) {
    return inflight
  }

  const promise = (async () => {
    const bundle = await ipc.loadPluginBundle(pluginId)
    const mod = await importPluginModule(bundle.jsCode)
    bundleCache.set(pluginId, bundle)
    moduleCache.set(pluginId, mod)
    return { bundle, mod }
  })().finally(() => {
    inflightLoads.delete(pluginId)
  })

  inflightLoads.set(pluginId, promise)
  return promise
}
