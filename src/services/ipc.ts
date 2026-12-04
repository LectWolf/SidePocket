import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  AppStateSnapshot,
  BackupSummary,
  BuiltinPluginBrief,
  CardInstance,
  ClipboardImportResult,
  ClipboardPayload,
  DirectoryListing,
  DispatchedNotification,
  DnsRecordResult,
  DockSide,
  FileOpenMode,
  IngestSummary,
  InstalledPluginInfo,
  NotificationMode,
  NotificationPosition,
  PluginBundle,
  PluginFsEntry,
  PluginHttpRequest,
  PluginHttpResponse,
  PluginImportPreview,
  PluginNotificationPayload,
  PluginNotifyActionEvent,
  PluginPreviewPayload,
  PluginSearchExecuteEvent,
  PluginSearchItemInput,
  PluginVaultFileInfo,
  RecentEntry,
  RichDropPayload,
  RunningWindowInfo,
  SearchableFile,
  ShellExecResult,
  SpaceTab,
  StoredPluginSearchItem,
  TcpConnectResult,
  TcpReadResult,
  ThemeMode,
  UdpExchangeResult,
  UninstallInfo,
  UninstallProgressEvent,
  UninstallRequest,
  UninstallResult,
  UpdateChannel,
  UpdateCheckResult,
  UpdateProgressEvent,
  VisibilityPolicy,
} from '@/types/app'

export const ipc = {
  getAppState: () => invoke<AppStateSnapshot>('get_app_state'),
  openDrawer: (fromPointer = false) =>
    invoke<void>('open_drawer', { fromPointer }),
  closeDrawer: () => invoke<void>('close_drawer'),
  toggleDrawer: () => invoke<void>('toggle_drawer'),
  openLauncher: () => invoke<void>('open_launcher'),
  closeLauncher: () => invoke<void>('close_launcher'),
  toggleLauncher: () => invoke<void>('toggle_launcher'),
  setDrawerPinned: (pinned: boolean) => invoke<void>('set_drawer_pinned', { pinned }),
  setDrawerInteractionLocked: (locked: boolean) =>
    invoke<void>('set_drawer_interaction_locked', { locked }),
  setDockSide: (side: DockSide) => invoke<void>('set_dock_side', { side }),
  setDockMonitor: (monitorName: string | null) =>
    invoke<void>('set_dock_monitor', { monitorName }),
  setDrawerWidth: (width: number) => invoke<void>('set_drawer_width', { width }),
  setHoverToOpen: (enabled: boolean) => invoke<void>('set_hover_to_open', { enabled }),
  setVisibilityPolicy: (policy: VisibilityPolicy) =>
    invoke<void>('set_visibility_policy', { policy }),
  setExcludedProcesses: (processes: string[]) =>
    invoke<void>('set_excluded_processes', { processes }),
  listRunningWindows: () => invoke<RunningWindowInfo[]>('list_running_windows'),
  captureWindowProcess: () =>
    invoke<RunningWindowInfo | null>('capture_window_process'),
  setGlobalShortcut: (shortcut: string) =>
    invoke<void>('set_global_shortcut', { shortcut }),
  setLaunchOnStartup: (enabled: boolean) =>
    invoke<void>('set_launch_on_startup', { enabled }),
  setFileOpenMode: (mode: FileOpenMode) =>
    invoke<void>('set_file_open_mode', { mode }),
  setThemeMode: (mode: ThemeMode) => invoke<void>('set_theme_mode', { mode }),
  reportSystemTheme: (isDark: boolean) => invoke<void>('report_system_theme', { isDark }),
  dragHandleTo: (persist = false, grabOffsetY?: number) =>
    invoke<void>('drag_handle_to', { persist, grabOffsetY }),
  openSettings: () => invoke<void>('open_settings'),
  setHandleMenuOpen: (open: boolean, itemCount = 0) =>
    invoke<{ capsuleTop: number; menuX: number; menuY: number } | null>('set_handle_menu_open', {
      open,
      itemCount,
    }),
  exitApp: () => invoke<void>('exit_app'),
  showDesktop: (monitorName?: string | null) =>
    invoke<void>('show_desktop', { monitorName: monitorName ?? null }),

  // 工作区与卡片管理
  setActiveSpace: (spaceId: string) => invoke<void>('set_active_space', { spaceId }),
  addCard: (
    spaceId: string,
    pluginId: string,
    title: string,
    config?: Record<string, unknown>,
  ) => invoke<CardInstance>('add_card', { spaceId, pluginId, title, config }),
  updateCard: (
    cardId: string,
    patch: {
      spaceId?: string
      title?: string
      viewMode?: 'grid' | 'list'
      collapsed?: boolean
      config?: Record<string, unknown>
    },
  ) => invoke<void>('update_card', { cardId, ...patch }),
  reorderCards: (spaceId: string, orderedCardIds: string[]) =>
    invoke<void>('reorder_cards', { spaceId, orderedCardIds }),
  deleteCard: (cardId: string) =>
    invoke<[CardInstance, number] | null>('delete_card', { cardId }),
  restoreCard: (card: CardInstance, index?: number) =>
    invoke<void>('restore_card', { card, index }),

  // 备份与异常恢复
  listBackups: () => invoke<BackupSummary[]>('list_backups'),
  createBackup: () => invoke<BackupSummary>('create_backup'),
  restoreBackup: (backupId: string) =>
    invoke<AppStateSnapshot>('restore_backup', { backupId }),
  dismissRecovery: () => invoke<void>('dismiss_recovery'),
  exportBackupDialog: () => invoke<string | null>('export_backup_dialog'),
  importBackupDialog: () => invoke<AppStateSnapshot | null>('import_backup_dialog'),

  // Phase 3: 真实空间、图标、目录监听、最近使用与搜索
  setDefaultCopyOnDrop: (enabled: boolean) =>
    invoke<void>('set_default_copy_on_drop', { enabled }),
  setVaultPathDialog: () => invoke<string | null>('set_vault_path_dialog'),
  migrateDataDirDialog: () => invoke<string | null>('migrate_data_dir_dialog'),
  pickFolderDialog: () => invoke<string | null>('pick_folder_dialog'),
  listCardEntries: (cardId: string, subPath?: string, sortBy?: string) =>
    invoke<DirectoryListing>('list_card_entries', { cardId, subPath, sortBy }),
  syncWatchedDirs: (dirs: string[]) => invoke<void>('sync_watched_dirs', { dirs }),
  getFileIcons: (paths: string[]) =>
    invoke<Record<string, string>>('get_file_icons', { paths }),
  ingestDroppedPaths: (
    cardId: string,
    subPath: string | undefined,
    paths: string[],
    copyMode?: boolean,
    conflictPolicy?: 'ask' | 'rename' | 'overwrite' | 'skip',
  ) =>
    invoke<IngestSummary>('ingest_dropped_paths', {
      cardId,
      subPath,
      paths,
      copyMode,
      conflictPolicy,
    }),
  openFileEntry: (path: string, asAdmin = false, recordRecent = true) =>
    invoke<void>('open_file_entry', { path, asAdmin, recordRecent }),
  revealInExplorer: (path: string) => invoke<void>('reveal_in_explorer', { path }),
  createFolderInCard: (cardId: string, subPath: string | undefined, name: string) =>
    invoke<string>('create_folder_in_card', { cardId, subPath, name }),
  renameFileEntry: (path: string, newName: string) =>
    invoke<string>('rename_file_entry', { path, newName }),
  trashFileEntry: (path: string) => invoke<void>('trash_file_entry', { path }),
  restoreTrashedEntry: (path: string) =>
    invoke<void>('restore_trashed_entry', { path }),
  getRecentItems: () => invoke<RecentEntry[]>('get_recent_items'),
  removeRecentItem: (path: string) => invoke<void>('remove_recent_item', { path }),
  clearRecentItems: () => invoke<void>('clear_recent_items'),
  restoreRecentItems: (items: RecentEntry[]) =>
    invoke<void>('restore_recent_items', { items }),
  listSearchableFiles: () => invoke<SearchableFile[]>('list_searchable_files'),

  // Phase 4: 空间标签页与外部插件引擎
  addSpace: (name: string) => invoke<SpaceTab>('add_space', { name }),
  renameSpace: (spaceId: string, name: string) =>
    invoke<void>('rename_space', { spaceId, name }),
  reorderSpaces: (orderedSpaceIds: string[]) =>
    invoke<void>('reorder_spaces', { orderedSpaceIds }),
  deleteSpace: (spaceId: string) =>
    invoke<[SpaceTab, number, CardInstance[]] | null>('delete_space', { spaceId }),
  restoreSpace: (space: SpaceTab, index: number | undefined, cards: CardInstance[]) =>
    invoke<void>('restore_space', { space, index, cards }),

  listInstalledPlugins: () => invoke<InstalledPluginInfo[]>('list_installed_plugins'),
  loadPluginBundle: (pluginId: string) =>
    invoke<PluginBundle>('load_plugin_bundle', { pluginId }),
  setPluginEnabled: (pluginId: string, enabled: boolean) =>
    invoke<void>('set_plugin_enabled', { pluginId, enabled }),
  importPluginDialog: () => invoke<InstalledPluginInfo | null>('import_plugin_dialog'),
  inspectPluginDialog: () => invoke<PluginImportPreview | null>('inspect_plugin_dialog'),
  inspectPluginZipDialog: () => invoke<PluginImportPreview | null>('inspect_plugin_zip_dialog'),
  confirmImportPlugin: (sourceDir: string, cleanupDir?: string | null) =>
    invoke<InstalledPluginInfo>('confirm_import_plugin', {
      sourceDir,
      cleanupDir: cleanupDir ?? null,
    }),
  cancelImportPluginStaging: (cleanupDir?: string | null) =>
    invoke<void>('cancel_import_plugin_staging', { cleanupDir: cleanupDir ?? null }),
  exportPluginZipDialog: (pluginId: string) =>
    invoke<string | null>('export_plugin_zip_dialog', { pluginId }),
  uninstallPlugin: (pluginId: string) =>
    invoke<void>('uninstall_plugin', { pluginId }),
  listMissingBuiltinPlugins: () =>
    invoke<BuiltinPluginBrief[]>('list_missing_builtin_plugins'),
  restoreBuiltinPlugins: (pluginId?: string) =>
    invoke<string[]>('restore_builtin_plugins', { pluginId: pluginId ?? null }),
  openPluginsDir: () => invoke<void>('open_plugins_dir'),
  pluginStorageGet: (pluginId: string, key: string) =>
    invoke<unknown>('plugin_storage_get', { pluginId, key }),
  pluginStorageSet: (pluginId: string, key: string, value: unknown) =>
    invoke<void>('plugin_storage_set', { pluginId, key, value }),
  pluginStorageDelete: (pluginId: string, key: string) =>
    invoke<void>('plugin_storage_delete', { pluginId, key }),
  pluginNetDnsQuery: (pluginId: string, name: string, recordType: string) =>
    invoke<DnsRecordResult[]>('plugin_net_dns_query', { pluginId, name, recordType }),
  pluginNetTcpConnect: (
    pluginId: string,
    host: string,
    port: number,
    timeoutMs?: number,
  ) =>
    invoke<TcpConnectResult>('plugin_net_tcp_connect', {
      pluginId,
      host,
      port,
      timeoutMs: timeoutMs ?? null,
    }),
  pluginNetTcpWrite: (pluginId: string, connId: number, dataBase64: string) =>
    invoke<void>('plugin_net_tcp_write', { pluginId, connId, dataBase64 }),
  pluginNetTcpRead: (
    pluginId: string,
    connId: number,
    maxBytes?: number,
    timeoutMs?: number,
  ) =>
    invoke<TcpReadResult>('plugin_net_tcp_read', {
      pluginId,
      connId,
      maxBytes: maxBytes ?? null,
      timeoutMs: timeoutMs ?? null,
    }),
  pluginNetTcpClose: (pluginId: string, connId: number) =>
    invoke<void>('plugin_net_tcp_close', { pluginId, connId }),
  pluginNetUdpExchange: (
    pluginId: string,
    host: string,
    port: number,
    dataBase64: string,
    timeoutMs?: number,
    maxBytes?: number,
  ) =>
    invoke<UdpExchangeResult>('plugin_net_udp_exchange', {
      pluginId,
      host,
      port,
      dataBase64,
      timeoutMs: timeoutMs ?? null,
      maxBytes: maxBytes ?? null,
    }),
  pluginNetHttpRequest: (pluginId: string, options: PluginHttpRequest) =>
    invoke<PluginHttpResponse>('plugin_net_http_request', { pluginId, options }),
  pluginShellExec: (
    pluginId: string,
    program: string,
    args: string[] = [],
    cwd?: string,
    env?: Record<string, string>,
    timeoutMs?: number,
  ) =>
    invoke<ShellExecResult>('plugin_shell_exec', {
      pluginId,
      program,
      args,
      cwd: cwd ?? null,
      env: env ?? null,
      timeoutMs: timeoutMs ?? null,
    }),
  pluginShellOpen: (pluginId: string, target: string) =>
    invoke<void>('plugin_shell_open', { pluginId, target }),
  pluginFsReadText: (pluginId: string, path: string) =>
    invoke<string>('plugin_fs_read_text', { pluginId, path }),
  pluginFsWriteText: (pluginId: string, path: string, content: string) =>
    invoke<void>('plugin_fs_write_text', { pluginId, path, content }),
  pluginFsReadDir: (pluginId: string, path: string) =>
    invoke<PluginFsEntry[]>('plugin_fs_read_dir', { pluginId, path }),
  pluginFsExists: (pluginId: string, path: string) =>
    invoke<boolean>('plugin_fs_exists', { pluginId, path }),
  pluginVaultWriteBase64: (pluginId: string, fileName: string, base64Data: string) =>
    invoke<string>('plugin_vault_write_base64', { pluginId, fileName, base64Data }),
  pluginVaultReadBase64: (pluginId: string, fileName: string) =>
    invoke<string>('plugin_vault_read_base64', { pluginId, fileName }),
  pluginVaultDelete: (pluginId: string, fileName: string) =>
    invoke<void>('plugin_vault_delete', { pluginId, fileName }),
  pluginVaultImportFile: (pluginId: string, sourcePath: string) =>
    invoke<PluginVaultFileInfo>('plugin_vault_import_file', { pluginId, sourcePath }),
  pluginVaultFetchImageUrl: (pluginId: string, url: string, referer?: string) =>
    invoke<PluginVaultFileInfo>('plugin_vault_fetch_image_url', {
      pluginId,
      url,
      referer: referer ?? null,
    }),
  pluginVaultImportClipboard: (pluginId: string) =>
    invoke<ClipboardImportResult>('plugin_vault_import_clipboard', { pluginId }),
  pluginVaultResolvePath: (pluginId: string, fileName: string) =>
    invoke<string>('plugin_vault_resolve_path', { pluginId, fileName }),
  copyTextToClipboard: (text: string, html?: string) =>
    invoke<void>('copy_text_to_clipboard', { text, html: html ?? null }),
  copyFilesToClipboard: (paths: string[]) =>
    invoke<void>('copy_files_to_clipboard', { paths }),
  copyImageToClipboard: (pngBase64: string, filePath?: string) =>
    invoke<void>('copy_image_to_clipboard', {
      pngBase64,
      filePath: filePath ?? null,
    }),
  copyImageFileToClipboard: (path: string) =>
    invoke<void>('copy_image_file_to_clipboard', { path }),
  copyImageBytesToClipboard: (pngBytes: ArrayBuffer, filePath?: string) =>
    invoke<void>(
      'copy_image_bytes_to_clipboard',
      pngBytes,
      filePath ? { headers: { 'x-file-path': encodeURIComponent(filePath) } } : undefined,
    ),
  readClipboardPayload: () => invoke<ClipboardPayload>('read_clipboard_payload'),

  onStateChanged: (handler: (snapshot: AppStateSnapshot) => void): Promise<UnlistenFn> =>
    listen<AppStateSnapshot>('app:state-changed', (event) => handler(event.payload)),
  onLauncherOpened: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>('launcher:opened', () => handler()),
  onDirChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>('space:dir-changed', () => handler()),
  onRecentChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>('app:recent-changed', () => handler()),
  onPluginsChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>('plugins:changed', () => handler()),
  onHandleCloseMenu: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>('handle:close-menu', () => handler()),
  onDrawerRichDrop: (handler: (payload: RichDropPayload) => void): Promise<UnlistenFn> =>
    listen<RichDropPayload>('drawer:rich-drop', (event) => handler(event.payload)),

  setUpdateChannel: (channel: UpdateChannel) =>
    invoke<void>('set_update_channel', { channel }),
  setUpdateCdnUrl: (url: string) => invoke<void>('set_update_cdn_url', { url }),
  checkForUpdates: (customCdnUrl?: string) =>
    invoke<UpdateCheckResult>('check_for_updates', { customCdnUrl }),
  downloadAndInstallUpdate: (payload: {
    installerUrl: string
    mirrors: string[]
    fileName: string
    expectedSha256: string
    expectedSize: number
  }) => invoke<void>('download_and_install_update', payload),
  openExternalUrl: (url: string) => invoke<void>('open_external_url', { url }),
  onUpdaterProgress: (handler: (ev: UpdateProgressEvent) => void): Promise<UnlistenFn> =>
    listen<UpdateProgressEvent>('updater:progress', (event) => handler(event.payload)),

  getUninstallInfo: () => invoke<UninstallInfo>('get_uninstall_info'),
  runUninstall: (req: UninstallRequest) => invoke<UninstallResult>('run_uninstall', { req }),
  finishUninstallAndExit: (pendingCacheDirs?: string[]) =>
    invoke<void>('finish_uninstall_and_exit', { pendingCacheDirs }),
  openPathInExplorer: (path: string) => invoke<void>('open_path_in_explorer', { path }),
  startExternalFileDrag: (paths: string[]) =>
    invoke<string>('start_external_file_drag', { paths }),
  startExternalTextDrag: (text: string, html?: string) =>
    invoke<string>('start_external_text_drag', { text, html: html ?? null }),
  onUninstallProgress: (handler: (ev: UninstallProgressEvent) => void): Promise<UnlistenFn> =>
    listen<UninstallProgressEvent>('uninstall:progress', (event) => handler(event.payload)),

  pluginSearchSetItems: (
    cardId: string,
    pluginId: string,
    items: PluginSearchItemInput[],
  ) => invoke<void>('plugin_search_set_items', { cardId, pluginId, items }),
  listPluginSearchItems: () =>
    invoke<StoredPluginSearchItem[]>('list_plugin_search_items'),
  executePluginSearchItem: (cardId: string, itemId: string) =>
    invoke<void>('execute_plugin_search_item', { cardId, itemId }),
  onPluginSearchExecute: (
    handler: (ev: PluginSearchExecuteEvent) => void,
  ): Promise<UnlistenFn> =>
    listen<PluginSearchExecuteEvent>('plugin:search-execute', (event) => handler(event.payload)),

  setNotificationMode: (mode: NotificationMode) =>
    invoke<void>('set_notification_mode', { mode }),
  setNotificationMonitor: (monitor: string | null) =>
    invoke<void>('set_notification_monitor', { monitor }),
  setNotificationPosition: (position: NotificationPosition) =>
    invoke<void>('set_notification_position', { position }),
  sendTestNotification: () => invoke<void>('send_test_notification'),
  listActiveNotifications: () =>
    invoke<DispatchedNotification[]>('list_active_notifications'),
  setNotifyWindowHeight: (logicalHeight: number) =>
    invoke<void>('set_notify_window_height', { logicalHeight }),
  notifyItemClosed: (id: string) => invoke<void>('notify_item_closed', { id }),
  notifyActionClicked: (
    id: string,
    pluginId: string,
    cardId: string | null,
    actionId: string,
  ) => invoke<void>('notify_action_clicked', { id, pluginId, cardId, actionId }),
  pluginNotifySend: (
    pluginId: string,
    cardId: string | null,
    payload: PluginNotificationPayload,
  ) => invoke<string>('plugin_notify_send', { pluginId, cardId, payload }),
  pluginNotifyDismiss: (pluginId: string, id: string) =>
    invoke<void>('plugin_notify_dismiss', { pluginId, id }),
  onPluginNotifyAction: (
    handler: (ev: PluginNotifyActionEvent) => void,
  ): Promise<UnlistenFn> =>
    listen<PluginNotifyActionEvent>('plugin:notify-action', (event) => handler(event.payload)),
  onNotifyPush: (
    handler: (notif: DispatchedNotification) => void,
  ): Promise<UnlistenFn> =>
    listen<DispatchedNotification>('notify:push', (event) => handler(event.payload)),
  onNotifyDismiss: (handler: (id: string) => void): Promise<UnlistenFn> =>
    listen<string>('notify:dismiss', (event) => handler(event.payload)),

  openPreviewWindow: (payload: PluginPreviewPayload) =>
    invoke<void>('open_preview_window', { payload }),
  getPreviewPayload: () => invoke<PluginPreviewPayload | null>('get_preview_payload'),
  closePreviewWindow: () => invoke<void>('close_preview_window'),
  setPreviewFullscreen: (fullscreen: boolean) =>
    invoke<boolean>('set_preview_fullscreen', { fullscreen }),
  onPreviewUpdate: (
    handler: (payload: PluginPreviewPayload) => void,
  ): Promise<UnlistenFn> =>
    listen<PluginPreviewPayload>('preview:update', (event) => handler(event.payload)),
  onPreviewClosed: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>('preview:closed', () => handler()),
}
