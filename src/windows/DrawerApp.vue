<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  Activity,
  AlertTriangle,
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  Bell,
  Calendar,
  Check,
  ChevronDown,
  ClipboardPaste,
  Clock,
  Code,
  Copy,
  Cpu,
  Database,
  Download,
  ExternalLink,
  FileText,
  Folder,
  FolderInput,
  FolderOpen,
  FolderPlus,
  Globe,
  Inbox,
  LayoutGrid,
  List,
  Mic,
  Monitor,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Puzzle,
  RefreshCw,
  RotateCcw,
  Search,
  Server,
  Settings,
  Shield,
  SlidersHorizontal,
  Sparkles,
  Terminal,
  Timer,
  Trash2,
  XCircle,
} from 'lucide-vue-next'
import SidePocketMark from '@/components/common/SidePocketMark.vue'
import ExternalPluginCard from '@/components/drawer/ExternalPluginCard.vue'
import FileEntryList from '@/components/drawer/FileEntryList.vue'
import SpButton from '@/components/ui/SpButton.vue'
import SpContextMenu from '@/components/ui/SpContextMenu.vue'
import SpIconButton from '@/components/ui/SpIconButton.vue'
import SpInput from '@/components/ui/SpInput.vue'
import SpModal from '@/components/ui/SpModal.vue'
import SpRecoveryModal from '@/components/ui/SpRecoveryModal.vue'
import SpScrollArea from '@/components/ui/SpScrollArea.vue'
import SpSelect from '@/components/ui/SpSelect.vue'
import SpToastHost from '@/components/ui/SpToastHost.vue'
import { useFileIcons } from '@/composables/useFileIcons'
import { useToast } from '@/composables/useToast'
import { clearPluginCache } from '@/plugins/sdk'
import { ipc } from '@/services/ipc'
import { useAppStore } from '@/stores/app'
import type {
  CardInstance,
  ContextMenuItem,
  DirectoryListing,
  FileEntry,
  IngestSummary,
  InstalledPluginInfo,
  PluginContextMenuItem,
  PluginDragStartPayload,
  PluginFormModalOptions,
  PluginNotifyActionEvent,
  RecentEntry,
  RichDropPayload,
  SpaceTab,
} from '@/types/app'
import { matchPinyin } from '@/utils/search'

interface AddablePlugin {
  pluginId: string
  name: string
  desc: string
  defaultTitle: string
  icon: unknown
  available: boolean
}

const store = useAppStore()
const toast = useToast()
const { ensureIcons, getIcon } = useFileIcons()

const searchQuery = ref('')
const searchInputRef = ref<InstanceType<typeof SpInput> | null>(null)
const editMode = ref(false)
const pickerOpen = ref(false)
const pickerEl = ref<HTMLElement | null>(null)
const recoveryBusy = ref(false)

// 真实目录缓存 & 子目录面包屑
const listings = ref<Record<string, DirectoryListing>>({})
const cardSubPaths = ref<Record<string, string>>({})
const recentItems = ref<RecentEntry[]>([])
const selectedRecentPath = ref<string | null>(null)
const fileDragging = ref(false)

// 最近使用长文件名悬浮气泡
const recentTooltipEl = ref<HTMLElement | null>(null)
const recentTooltip = ref<{
  visible: boolean
  name: string
  path: string
  x: number
  y: number
  below: boolean
}>({
  visible: false,
  name: '',
  path: '',
  x: 0,
  y: 0,
  below: false,
})
let recentTooltipTimer: number | undefined

// 拖放状态（外部 OS/浏览器富媒体拖入 + 内部跨分组/跨空间/拖出外部）
const dragActive = ref(false)
const dragTargetCardId = ref<string | null>(null)
const externalHoverSpaceId = ref<string | null>(null)
const ctrlHeld = ref(false)
const pluginDropHandlers = new Map<string, (payload: RichDropPayload) => void | Promise<void>>()
const pluginActionHandlers = new Map<string, (actionId: string) => void | Promise<void>>()
const pluginSearchHandlers = new Map<string, (itemId: string) => void | Promise<void>>()
const pluginNotifyActionHandlers = new Map<
  string,
  (ev: PluginNotifyActionEvent) => void | Promise<void>
>()
const pluginDropCapableIds = ref<Set<string>>(new Set())
const pluginContextMenus = ref<Record<string, PluginContextMenuItem[]>>({})
const pluginPopupMenu = ref<{
  visible: boolean
  x: number
  y: number
  items: ContextMenuItem[]
  onSelect: ((actionId: string) => void | Promise<void>) | null
}>({
  visible: false,
  x: 0,
  y: 0,
  items: [],
  onSelect: null,
})
const pluginFormDialog = ref<{
  visible: boolean
  options: PluginFormModalOptions | null
  values: Record<string, string>
  errorMsg: string | null
  resolve: ((result: Record<string, string> | null) => void) | null
}>({
  visible: false,
  options: null,
  values: {},
  errorMsg: null,
  resolve: null,
})
const internalFileDrag = ref<{
  sourceCardId: string
  sourceSpaceId: string
  entry: FileEntry
  viewMode: 'grid' | 'list'
  x: number
  y: number
  offsetX: number
  offsetY: number
  width: number
  height: number
  defaultCopy: boolean
  dragKind?: 'file' | 'text'
  textContent?: string
  htmlContent?: string
  previewUrl?: string
  targetCardId: string | null
  hoverSpaceId: string | null
  handedOffToOs: boolean
} | null>(null)
let spaceAutoSwitchTimer: number | undefined
let spaceAutoSwitchTargetId: string | null = null
let pendingRecentDrag: {
  cardId: string
  viewMode: 'grid' | 'list'
  item: RecentEntry
  downX: number
  downY: number
  el: HTMLElement
} | null = null
let recentDidDrag = false
const conflictDialog = ref<{
  visible: boolean
  cardId: string
  subPath?: string
  paths: string[]
  copyMode: boolean
  conflicts: string[]
}>({
  visible: false,
  cardId: '',
  paths: [],
  copyMode: false,
  conflicts: [],
})

// 重命名、新建子文件夹与新建空间弹窗
const renameDialog = ref<{
  visible: boolean
  mode: 'card' | 'file' | 'space'
  targetIdOrPath: string
  title: string
}>({
  visible: false,
  mode: 'card',
  targetIdOrPath: '',
  title: '',
})

const newFolderDialog = ref<{
  visible: boolean
  cardId: string
  name: string
}>({
  visible: false,
  cardId: '',
  name: '',
})

const newSpaceDialog = ref<{
  visible: boolean
  name: string
}>({
  visible: false,
  name: '',
})

const installedPlugins = ref<InstalledPluginInfo[]>([])

const spaceMenu = ref<{
  visible: boolean
  x: number
  y: number
  spaceId: string | null
}>({
  visible: false,
  x: 0,
  y: 0,
  spaceId: null,
})

const cardMenu = ref<{
  visible: boolean
  x: number
  y: number
  cardId: string | null
}>({
  visible: false,
  x: 0,
  y: 0,
  cardId: null,
})

const fileMenu = ref<{
  visible: boolean
  x: number
  y: number
  entry: FileEntry | null
  cardId: string | null
}>({
  visible: false,
  x: 0,
  y: 0,
  entry: null,
  cardId: null,
})

const recentMenu = ref<{
  visible: boolean
  x: number
  y: number
  item: RecentEntry | null
}>({
  visible: false,
  x: 0,
  y: 0,
  item: null,
})

const desktopMenu = ref<{
  visible: boolean
  x: number
  y: number
}>({
  visible: false,
  x: 0,
  y: 0,
})

const desktopMenuItems = computed<ContextMenuItem[]>(() => [
  ...store.state.monitors.map((m) => ({
    id: `mon:${m.name}`,
    label: `显示${m.label}桌面`,
    icon: Monitor,
  })),
  { id: 'div-mon', label: '', divider: true },
  { id: 'mon:all', label: '显示全部桌面', icon: Monitor },
])

function onDesktopButtonClick(e: MouseEvent) {
  if (store.state.monitors.length <= 1) {
    void store.showDesktop()
    return
  }
  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect()
  desktopMenu.value = {
    visible: true,
    x: rect.left,
    y: rect.bottom + 6,
  }
}

function onDesktopMenuSelect(actionId: string) {
  if (actionId === 'mon:all') {
    void store.showDesktop()
  } else if (actionId.startsWith('mon:')) {
    void store.showDesktop(actionId.slice('mon:'.length))
  }
}

// 在显示器边界内做 GPU 滑入/滑出（首帧确保先提交屏外态再过渡滑入）
const panelVisible = ref(false)
const drawerAsideEl = ref<HTMLElement | null>(null)
let hasPresentedOnce = false
let openAnimToken = 0
let openAnimTimer: number | undefined
let openRefreshTimer: number | undefined

watch(
  () => store.state.drawerOpen,
  (isOpen) => {
    window.clearTimeout(openAnimTimer)
    window.clearTimeout(openRefreshTimer)
    const token = ++openAnimToken

    if (isOpen) {
      panelVisible.value = false
      const startSlide = () => {
        if (token !== openAnimToken || !store.state.drawerOpen) return
        void drawerAsideEl.value?.offsetWidth
        panelVisible.value = true
        hasPresentedOnce = true
      }

      void nextTick(() => {
        if (token !== openAnimToken || !store.state.drawerOpen) return
        void drawerAsideEl.value?.getBoundingClientRect()
        if (!hasPresentedOnce) {
          openAnimTimer = window.setTimeout(() => {
            window.requestAnimationFrame(() => {
              window.requestAnimationFrame(startSlide)
            })
          }, 32)
        } else {
          window.requestAnimationFrame(() => {
            window.requestAnimationFrame(startSlide)
          })
        }
      })

      openRefreshTimer = window.setTimeout(() => {
        if (token !== openAnimToken || !store.state.drawerOpen) return
        void refreshAllVisibleCards()
      }, 160)
    } else {
      panelVisible.value = false
      editMode.value = false
      pickerOpen.value = false
      selectedRecentPath.value = null
    }
  },
  { immediate: true },
)

// 长按拖动卡片排序/跨空间移动状态 + 浮动跟随幽灵卡片
const draggingCardId = ref<string | null>(null)
const cardDragHoverSpaceId = ref<string | null>(null)
const previewOrderIds = ref<string[] | null>(null)
const cardGhost = ref<{
  title: string
  x: number
  y: number
  width: number
  height: number
} | null>(null)

const cardElMap = new Map<string, HTMLElement>()
let dragArmTimer: number | undefined
let pendingCard: CardInstance | null = null
let dragStartX = 0
let dragStartY = 0
let cardGhostOffsetX = 0
let cardGhostOffsetY = 0

function setCardRef(cardId: string, el: unknown) {
  if (el instanceof HTMLElement) {
    cardElMap.set(cardId, el)
  } else {
    cardElMap.delete(cardId)
  }
}

// 长按拖动空间标签页排序状态 + 浮动幽灵标签
const draggingSpaceId = ref<string | null>(null)
const previewSpaceOrderIds = ref<string[] | null>(null)
const spaceGhost = ref<{
  name: string
  x: number
  y: number
  width: number
  height: number
} | null>(null)

const spaceElMap = new Map<string, HTMLElement>()
let spaceDragArmTimer: number | undefined
let pendingSpace: SpaceTab | null = null
let spaceDragStartX = 0
let spaceDragStartY = 0
let spaceGhostOffsetX = 0
let didSpaceDragMove = false

function setSpaceRef(spaceId: string, el: unknown) {
  if (el instanceof HTMLElement) {
    spaceElMap.set(spaceId, el)
  } else {
    spaceElMap.delete(spaceId)
  }
}

const orderedSpaces = computed(() => {
  const base = store.state.workspace.spaces
  if (!previewSpaceOrderIds.value) return base
  const map = new Map(base.map((s) => [s.id, s]))
  const ordered = previewSpaceOrderIds.value
    .map((id) => map.get(id))
    .filter((s): s is SpaceTab => Boolean(s))
  for (const s of base) {
    if (!ordered.some((o) => o.id === s.id)) ordered.push(s)
  }
  return ordered
})

watch(
  () => store.state.workspace.spaces,
  () => {
    if (!draggingSpaceId.value) {
      previewSpaceOrderIds.value = null
    }
  },
)

watch(
  [
    editMode,
    pickerOpen,
    dragActive,
    fileDragging,
    () => internalFileDrag.value !== null,
    () => cardMenu.value.visible,
    () => fileMenu.value.visible,
    () => recentMenu.value.visible,
    () => spaceMenu.value.visible,
    () => desktopMenu.value.visible,
    () => pluginPopupMenu.value.visible,
    () => pluginFormDialog.value.visible,
    () => renameDialog.value.visible,
    () => newFolderDialog.value.visible,
    () => newSpaceDialog.value.visible,
    () => conflictDialog.value.visible,
    () => store.state.recovery.hasIssues,
    () => draggingCardId.value !== null,
    () => draggingSpaceId.value !== null,
  ],
  (flags) => {
    void store.setDrawerInteractionLocked(flags.some(Boolean))
  },
)

const GENERIC_ICON_MAP: Record<string, unknown> = {
  timer: Timer,
  mic: Mic,
  inbox: Inbox,
  server: Server,
  globe: Globe,
  terminal: Terminal,
  activity: Activity,
  cpu: Cpu,
  database: Database,
  code: Code,
  calendar: Calendar,
  bell: Bell,
  plus: Plus,
  refresh: RefreshCw,
  paste: ClipboardPaste,
  copy: Copy,
  pencil: Pencil,
  trash: Trash2,
  check: Check,
  clock: Clock,
  'arrow-up': ArrowUp,
  'arrow-down': ArrowDown,
  sliders: SlidersHorizontal,
  external: ExternalLink,
  puzzle: Puzzle,
}

function resolvePluginIcon(iconKey?: string) {
  if (!iconKey) return Puzzle
  return GENERIC_ICON_MAP[iconKey] ?? Puzzle
}

function toHostContextMenuItems(items: PluginContextMenuItem[]): ContextMenuItem[] {
  return items.map((item) => ({
    id: item.id,
    label: item.label,
    icon: item.checked ? Check : item.icon ? resolvePluginIcon(item.icon) : undefined,
    shortcut: item.shortcut,
    danger: item.danger,
    disabled: item.disabled,
    divider: item.divider,
    header: item.header,
    confirmLabel: item.confirmLabel,
  }))
}

const addablePlugins = computed<AddablePlugin[]>(() => {
  const core: AddablePlugin[] = [
    {
      pluginId: 'core.pocket-group',
      name: '收纳分组',
      desc: '可自由拖入应用、文件与文件夹整理收纳',
      defaultTitle: '新收纳分组',
      icon: FolderPlus,
      available: true,
    },
    {
      pluginId: 'core.folder-mirror',
      name: '文件夹映射',
      desc: '同步显示电脑里的指定文件夹内容',
      defaultTitle: '文件夹映射',
      icon: Folder,
      available: true,
    },
    {
      pluginId: 'core.recent',
      name: '最近使用',
      desc: '自动汇总近期打开过的应用和文档',
      defaultTitle: '最近使用',
      icon: Clock,
      available: true,
    },
  ]

  const externals: AddablePlugin[] = installedPlugins.value
    .filter((p) => p.enabled && !p.error)
    .map((p) => ({
      pluginId: p.manifest.id,
      name: p.manifest.name,
      desc: p.manifest.description || `扩展小组件`,
      defaultTitle: p.manifest.name,
      icon: resolvePluginIcon(p.manifest.icon),
      available: true,
    }))

  return [...core, ...externals]
})

const pluginBadgeMap: Record<string, string> = {
  'core.pocket-group': '托管空间',
  'core.folder-mirror': '目录映射',
  'core.recent': '最近使用',
}

const activeSpaceId = computed(() => store.state.workspace.activeSpaceId || 'common')

const activeSpaceCards = computed(() => {
  const base = store.state.workspace.cards.filter((c) => c.spaceId === activeSpaceId.value)
  if (!previewOrderIds.value) return base
  const map = new Map(base.map((c) => [c.id, c]))
  const ordered = previewOrderIds.value
    .map((id) => map.get(id))
    .filter((c): c is CardInstance => Boolean(c))
  for (const c of base) {
    if (!ordered.some((o) => o.id === c.id)) ordered.push(c)
  }
  return ordered
})

function dirOrderKey(cardId: string): string {
  return (cardSubPaths.value[cardId] || 'root').toLowerCase()
}

function getCardCustomOrder(card: CardInstance): string[] | undefined {
  const orders = card.config?.customOrders as Record<string, string[]> | undefined
  return orders?.[dirOrderKey(card.id)]
}

function applyCustomFileOrder(card: CardInstance, entries: FileEntry[]): FileEntry[] {
  const saved = getCardCustomOrder(card)
  if (!saved || saved.length === 0) return entries
  const rankMap = new Map(saved.map((name, idx) => [name.toLowerCase(), idx]))
  return [...entries].sort((a, b) => {
    const ra = rankMap.get(a.fileName.toLowerCase())
    const rb = rankMap.get(b.fileName.toLowerCase())
    if (ra !== undefined && rb !== undefined) return ra - rb
    if (ra !== undefined) return -1
    if (rb !== undefined) return 1
    return 0
  })
}

function cardVisibleEntries(card: CardInstance): FileEntry[] {
  const listing = listings.value[card.id]
  if (!listing) return []
  const ordered = applyCustomFileOrder(card, listing.entries)
  const q = searchQuery.value.trim()
  if (!q) return ordered
  if (matchPinyin(card.title, q)) return ordered
  return ordered.filter((e) => matchPinyin(e.name, q))
}

async function saveCardFileOrder(card: CardInstance, orderedFileNames: string[]) {
  const key = dirOrderKey(card.id)
  const prevOrders = (card.config?.customOrders as Record<string, string[]> | undefined) ?? {}
  const nextConfig = {
    ...(card.config ?? {}),
    customOrders: {
      ...prevOrders,
      [key]: orderedFileNames,
    },
  }
  await store.updateCard(card.id, { config: nextConfig })
}

async function resetCardFileOrder(card: CardInstance) {
  const key = dirOrderKey(card.id)
  const prevOrders = {
    ...((card.config?.customOrders as Record<string, string[]> | undefined) ?? {}),
  }
  delete prevOrders[key]
  const nextConfig = {
    ...(card.config ?? {}),
    customOrders: prevOrders,
  }
  await store.updateCard(card.id, { config: nextConfig })
  toast.show('已恢复默认文件排序')
}

const filteredRecentItems = computed(() => {
  const q = searchQuery.value.trim()
  const top = recentItems.value.slice(0, 12)
  if (!q) return top
  return recentItems.value.filter((item) => matchPinyin(item.name, q)).slice(0, 12)
})

function cardsForSpace(spaceId: string): CardInstance[] {
  const base = store.state.workspace.cards.filter((c) => c.spaceId === spaceId)
  if (spaceId !== activeSpaceId.value || !previewOrderIds.value) return base
  const map = new Map(base.map((c) => [c.id, c]))
  const ordered = previewOrderIds.value
    .map((id) => map.get(id))
    .filter((c): c is CardInstance => Boolean(c))
  for (const c of base) {
    if (!ordered.some((o) => o.id === c.id)) ordered.push(c)
  }
  return ordered
}

function cardMatchesSearch(c: CardInstance): boolean {
  const q = searchQuery.value.trim()
  if (!q) return true
  if (matchPinyin(c.title, q)) return true
  if (c.pluginId === 'core.recent') return filteredRecentItems.value.length > 0
  return cardVisibleEntries(c).length > 0
}

async function refreshCardListing(card: CardInstance) {
  if (card.pluginId !== 'core.pocket-group' && card.pluginId !== 'core.folder-mirror') {
    return
  }
  try {
    const subPath = cardSubPaths.value[card.id]
    const listing = await ipc.listCardEntries(card.id, subPath)
    listings.value = { ...listings.value, [card.id]: listing }
    const paths = listing.entries.slice(0, 60).map((e) => e.path)
    void ensureIcons(paths)
  } catch {
    // ignore missing folder errors
  }
}

async function refreshRecent() {
  recentItems.value = await ipc.getRecentItems()
  void ensureIcons(recentItems.value.slice(0, 12).map((i) => i.path))
}

async function refreshInstalledPlugins() {
  try {
    installedPlugins.value = await ipc.listInstalledPlugins()
  } catch {
    // ignore
  }
}

function syncWatchedDirsFromListings() {
  const watchDirs: string[] = []
  for (const c of activeSpaceCards.value) {
    const listing = listings.value[c.id]
    if (listing?.exists && listing.dirPath) {
      watchDirs.push(listing.dirPath)
    }
  }
  void ipc.syncWatchedDirs(watchDirs)
}

async function refreshAllVisibleCards() {
  const cards = activeSpaceCards.value
  await Promise.all([
    ...cards.map((c) => refreshCardListing(c)),
    refreshRecent(),
  ])
  syncWatchedDirsFromListings()
}

const shortcutKeys = computed(() =>
  store.state.globalShortcut
    .split('+')
    .map((k) => k.trim())
    .filter(Boolean),
)

watch(
  () => store.state.workspace.cards,
  () => {
    if (!draggingCardId.value) {
      previewOrderIds.value = null
    }
  },
)

watch(
  () => [activeSpaceId.value, store.state.workspace.cards.length, store.state.vaultPath],
  () => {
    void refreshAllVisibleCards()
  },
)

watch(activeSpaceId, () => {
  previewOrderIds.value = null
  draggingCardId.value = null
  cardGhost.value = null
  selectedRecentPath.value = null
})

// 卡片右键菜单（类型展示 + 视图切换 + 重命名/目录操作 + 原地二次确认移除）
const cardMenuItems = computed<ContextMenuItem[]>(() => {
  const card = activeSpaceCards.value.find((c) => c.id === cardMenu.value.cardId)
  if (!card) return []
  const extPlugin = installedPlugins.value.find((p) => p.manifest.id === card.pluginId)
  const typeLabel = pluginBadgeMap[card.pluginId] ?? extPlugin?.manifest.name ?? card.pluginId
  const items: ContextMenuItem[] = [
    { id: 'type-meta', label: `类型：${typeLabel}`, header: true },
  ]
  if (card.pluginId === 'core.pocket-group' || card.pluginId === 'core.folder-mirror') {
    items.push({
      id: 'toggle-view',
      label: card.viewMode === 'grid' ? '切换为列表视图' : '切换为网格视图',
      icon: card.viewMode === 'grid' ? List : LayoutGrid,
    })
    items.push({ id: 'rename', label: '重命名卡片', icon: Pencil })
    items.push({ id: 'new-folder', label: '新建子文件夹', icon: FolderPlus })
    items.push({ id: 'open-dir', label: '在资源管理器中打开', icon: ExternalLink })
    if (card.pluginId === 'core.folder-mirror') {
      items.push({ id: 'change-dir', label: '更改映射目录', icon: FolderInput })
    }
    if (getCardCustomOrder(card)?.length) {
      items.push({ id: 'reset-order', label: '恢复默认文件排序', icon: RotateCcw })
    }
  } else {
    if (card.pluginId === 'core.recent') {
      items.push({
        id: 'toggle-view',
        label: card.viewMode === 'grid' ? '切换为列表视图' : '切换为网格视图',
        icon: card.viewMode === 'grid' ? List : LayoutGrid,
      })
    }
    const customItems = pluginContextMenus.value[card.id]
    if (customItems && customItems.length > 0) {
      items.push(...toHostContextMenuItems(customItems))
      items.push({ id: 'div-plugin-end', label: '', divider: true })
    }
    items.push({ id: 'rename', label: '重命名卡片', icon: Pencil })
    if (!card.pluginId.startsWith('core.') && extPlugin) {
      items.push({ id: 'export-plugin-zip', label: '导出插件 (.zip)', icon: Download })
    }
    if (card.pluginId === 'core.recent') {
      items.push({
        id: 'clear-recent',
        label: '清空最近使用记录',
        confirmLabel: '再次点击确认清空',
        icon: XCircle,
        danger: true,
      })
    }
  }
  items.push({ id: 'div-1', label: '', divider: true })
  items.push({
    id: 'delete',
    label: '移除卡片',
    confirmLabel: '再次点击确认移除',
    icon: Trash2,
    danger: true,
  })
  return items
})

// 文件右键菜单（原地二次确认移入回收站 + 撤回）
const fileMenuItems = computed<ContextMenuItem[]>(() => {
  const entry = fileMenu.value.entry
  if (!entry) return []
  const isRunnable = ['exe', 'lnk', 'bat', 'cmd', 'ps1'].includes(entry.extension)
  const items: ContextMenuItem[] = [
    { id: 'open', label: entry.isDir ? '进入文件夹' : '打开', icon: FolderOpen },
  ]
  if (isRunnable) {
    items.push({ id: 'open-admin', label: '以管理员身份运行', icon: Shield })
  }
  items.push(
    { id: 'reveal', label: '打开所在位置', icon: ExternalLink },
    { id: 'rename', label: '重命名', icon: Pencil },
    { id: 'div-1', label: '', divider: true },
    {
      id: 'trash',
      label: '移入回收站',
      confirmLabel: '再次点击确认移入回收站',
      icon: Trash2,
      danger: true,
    },
  )
  return items
})

// 最近使用右键菜单（原地二次确认移除 + 撤回）
const recentMenuItems: ContextMenuItem[] = [
  { id: 'open', label: '打开', icon: FolderOpen },
  { id: 'reveal', label: '打开所在位置', icon: ExternalLink },
  { id: 'div-1', label: '', divider: true },
  {
    id: 'remove',
    label: '从最近列表中移除',
    confirmLabel: '再次点击确认移除',
    icon: Trash2,
    danger: true,
  },
]

function openCardContextMenu(e: MouseEvent, cardId: string) {
  e.preventDefault()
  cardMenu.value = { visible: true, x: e.clientX, y: e.clientY, cardId }
}

function openFileContextMenu(entry: FileEntry, e: MouseEvent, cardId: string) {
  e.preventDefault()
  fileMenu.value = { visible: true, x: e.clientX, y: e.clientY, entry, cardId }
}

function openRecentContextMenu(item: RecentEntry, e: MouseEvent) {
  e.preventDefault()
  hideRecentTooltip()
  recentMenu.value = { visible: true, x: e.clientX, y: e.clientY, item }
}

const spaceMenuItems = computed<ContextMenuItem[]>(() => [
  { id: 'new-space', label: '新建空间', icon: Plus },
  { id: 'rename-space', label: '重命名空间', icon: Pencil },
  { id: 'div-space', label: '', divider: true },
  {
    id: 'delete-space',
    label: '删除空间',
    confirmLabel: '再次点击确认删除',
    icon: Trash2,
    danger: true,
    disabled: store.state.workspace.spaces.length <= 1,
  },
])

function openSpaceContextMenu(spaceId: string, e: MouseEvent) {
  e.preventDefault()
  spaceMenu.value = { visible: true, x: e.clientX, y: e.clientY, spaceId }
}

async function onSpaceMenuSelect(actionId: string) {
  if (actionId === 'new-space') {
    newSpaceDialog.value = { visible: true, name: '' }
    return
  }
  const spaceId = spaceMenu.value.spaceId
  const space = store.state.workspace.spaces.find((s) => s.id === spaceId)
  if (!space || !spaceId) return
  if (actionId === 'rename-space') {
    renameDialog.value = {
      visible: true,
      mode: 'space',
      targetIdOrPath: space.id,
      title: space.name,
    }
  } else if (actionId === 'delete-space') {
    try {
      const removed = await store.deleteSpace(space.id)
      if (removed) {
        const [removedSpace, idx, removedCards] = removed
        toast.show(`已删除空间「${removedSpace.name}」`, 'danger', 5000, {
          label: '撤回',
          onClick: async () => {
            await store.restoreSpace(removedSpace, idx, removedCards)
            toast.show(`已恢复空间「${removedSpace.name}」`, 'success')
          },
        })
      }
    } catch (err) {
      toast.show(String(err), 'danger')
    }
  }
}

async function submitNewSpace() {
  const name = newSpaceDialog.value.name.trim()
  if (!name) {
    toast.show('空间名称不能为空', 'warning')
    return
  }
  try {
    await store.addSpace(name)
    newSpaceDialog.value.visible = false
    newSpaceDialog.value.name = ''
    toast.show(`已新建空间「${name}」`, 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function onCardMenuSelect(actionId: string) {
  const card = activeSpaceCards.value.find((c) => c.id === cardMenu.value.cardId)
  if (!card) return
  if (actionId === 'toggle-view') {
    const next = card.viewMode === 'grid' ? 'list' : 'grid'
    await store.updateCard(card.id, { viewMode: next })
  } else if (actionId === 'rename') {
    renameDialog.value = {
      visible: true,
      mode: 'card',
      targetIdOrPath: card.id,
      title: card.title,
    }
  } else if (actionId === 'export-plugin-zip') {
    try {
      const saved = await ipc.exportPluginZipDialog(card.pluginId)
      if (saved) {
        toast.show('已导出为 ZIP 插件包', 'success')
      }
    } catch (err) {
      toast.show(String(err), 'danger')
    }
  } else if (actionId === 'new-folder') {
    newFolderDialog.value = { visible: true, cardId: card.id, name: '新建文件夹' }
  } else if (actionId === 'open-dir') {
    const dir = listings.value[card.id]?.dirPath
    if (dir) await ipc.openFileEntry(dir, false, false)
  } else if (actionId === 'change-dir') {
    await changeMirrorDirectory(card)
  } else if (actionId === 'reset-order') {
    await resetCardFileOrder(card)
  } else if (actionId === 'clear-recent') {
    const prevSnapshot = [...recentItems.value]
    await ipc.clearRecentItems()
    toast.show('已清空最近使用记录', 'danger', 5000, {
      label: '撤回',
      onClick: async () => {
        await ipc.restoreRecentItems(prevSnapshot)
        toast.show('已恢复最近使用记录', 'success')
      },
    })
  } else if (actionId === 'delete') {
    const result = await store.deleteCard(card.id)
    if (result) {
      const [removedCard, originalIdx] = result
      toast.show(`已移除「${removedCard.title}」`, 'danger', 5000, {
        label: '撤回',
        onClick: async () => {
          await store.restoreCard(removedCard, originalIdx)
          toast.show(`已撤回移除「${removedCard.title}」`, 'success')
        },
      })
    }
  } else {
    const handler = pluginActionHandlers.get(card.id)
    if (handler) {
      await handler(actionId)
    }
  }
}

async function onFileMenuSelect(actionId: string) {
  const entry = fileMenu.value.entry
  const cardId = fileMenu.value.cardId
  if (!entry || !cardId) return

  if (actionId === 'open') {
    await handleOpenEntry(cardId, entry)
  } else if (actionId === 'open-admin') {
    try {
      await ipc.openFileEntry(entry.path, true, true)
    } catch (err) {
      toast.show(String(err), 'danger')
    }
  } else if (actionId === 'reveal') {
    await ipc.revealInExplorer(entry.path)
  } else if (actionId === 'rename') {
    renameDialog.value = {
      visible: true,
      mode: 'file',
      targetIdOrPath: entry.path,
      title: entry.fileName,
    }
  } else if (actionId === 'trash') {
    try {
      await ipc.trashFileEntry(entry.path)
      toast.show(`已移入回收站：${entry.name}`, 'danger', 5000, {
        label: '撤回',
        onClick: async () => {
          try {
            await ipc.restoreTrashedEntry(entry.path)
            toast.show(`已从回收站还原：${entry.name}`, 'success')
          } catch (err) {
            toast.show(String(err), 'danger')
          }
        },
      })
    } catch (err) {
      toast.show(String(err), 'danger')
    }
  }
}

async function onRecentMenuSelect(actionId: string) {
  const item = recentMenu.value.item
  if (!item) return
  if (actionId === 'open') {
    await handleOpenRecent(item)
  } else if (actionId === 'reveal') {
    await ipc.revealInExplorer(item.path)
  } else if (actionId === 'remove') {
    const prevSnapshot = [...recentItems.value]
    await ipc.removeRecentItem(item.path)
    toast.show(`已移除记录：${item.name}`, 'danger', 5000, {
      label: '撤回',
      onClick: async () => {
        await ipc.restoreRecentItems(prevSnapshot)
        toast.show('已撤回移除', 'success')
      },
    })
  }
}

function onRecentPointerDown(card: CardInstance, item: RecentEntry, e: PointerEvent) {
  hideRecentTooltip()
  if (e.button !== 0) return
  recentDidDrag = false
  pendingRecentDrag = {
    cardId: card.id,
    viewMode: card.viewMode,
    item,
    downX: e.clientX,
    downY: e.clientY,
    el: e.currentTarget as HTMLElement,
  }
}

function onRecentItemClick(item: RecentEntry, e: MouseEvent) {
  if (recentDidDrag) {
    recentDidDrag = false
    return
  }
  if (store.state.fileOpenMode === 'single') {
    void handleOpenRecent(item, e)
  } else {
    selectedRecentPath.value = item.path
  }
}

function onRecentItemDblClick(item: RecentEntry, e: MouseEvent) {
  if (recentDidDrag) {
    recentDidDrag = false
    return
  }
  if (store.state.fileOpenMode === 'double') {
    selectedRecentPath.value = null
    void handleOpenRecent(item, e)
  }
}

function onRecentMouseEnter(item: RecentEntry, e: MouseEvent) {
  const target = e.currentTarget as HTMLElement
  window.clearTimeout(recentTooltipTimer)
  recentTooltipTimer = window.setTimeout(async () => {
    const rect = target.getBoundingClientRect()
    const below = rect.top < 72
    const y = below ? rect.bottom + 6 : rect.top - 6
    recentTooltip.value = {
      visible: true,
      name: item.name,
      path: item.path,
      x: rect.left,
      y,
      below,
    }
    await nextTick()
    const tipW = recentTooltipEl.value?.getBoundingClientRect().width ?? 160
    const centeredX = rect.left + rect.width / 2 - tipW / 2
    const maxX = Math.max(8, window.innerWidth - tipW - 8)
    recentTooltip.value = {
      ...recentTooltip.value,
      x: Math.min(Math.max(8, centeredX), maxX),
    }
  }, 300)
}

async function resetCardRoot(card: CardInstance) {
  if (!cardSubPaths.value[card.id]) return
  try {
    const listing = await ipc.listCardEntries(card.id)
    const next = { ...cardSubPaths.value }
    delete next[card.id]
    cardSubPaths.value = next
    listings.value = { ...listings.value, [card.id]: listing }
    void ensureIcons(listing.entries.slice(0, 60).map((e) => e.path))
    syncWatchedDirsFromListings()
  } catch {
    // ignore missing folder errors
  }
}

function hideRecentTooltip() {
  window.clearTimeout(recentTooltipTimer)
  recentTooltip.value.visible = false
}

async function handleOpenEntry(cardId: string, entry: FileEntry, event?: MouseEvent) {
  if (entry.isDir) {
    const card = activeSpaceCards.value.find((c) => c.id === cardId)
    if (card) {
      try {
        const listing = await ipc.listCardEntries(card.id, entry.path)
        cardSubPaths.value = { ...cardSubPaths.value, [cardId]: entry.path }
        listings.value = { ...listings.value, [cardId]: listing }
        void ensureIcons(listing.entries.slice(0, 60).map((e) => e.path))
        syncWatchedDirsFromListings()
      } catch {
        // ignore inaccessible folder
      }
    }
    return
  }

  try {
    await ipc.openFileEntry(entry.path, false, true)
    if (!event?.ctrlKey && !store.state.drawerPinned) {
      void store.closeDrawer()
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handleOpenRecent(item: RecentEntry, event?: MouseEvent) {
  hideRecentTooltip()
  try {
    await ipc.openFileEntry(item.path, false, true)
    if (!event?.ctrlKey && !store.state.drawerPinned) {
      void store.closeDrawer()
    }
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function navigateUp(card: CardInstance) {
  const cur = cardSubPaths.value[card.id]
  if (!cur) return
  try {
    const base = await ipc.listCardEntries(card.id)
    const normCur = cur.replace(/[/\\]+$/, '')
    const normBase = base.dirPath.replace(/[/\\]+$/, '')
    let nextSub: string | undefined
    if (normCur.toLowerCase() !== normBase.toLowerCase()) {
      const idx = Math.max(normCur.lastIndexOf('\\'), normCur.lastIndexOf('/'))
      const parent = idx > 0 ? normCur.slice(0, idx) : ''
      if (parent && parent.toLowerCase() !== normBase.toLowerCase()) {
        nextSub = parent
      }
    }
    const listing = nextSub ? await ipc.listCardEntries(card.id, nextSub) : base
    const next = { ...cardSubPaths.value }
    if (nextSub) {
      next[card.id] = nextSub
    } else {
      delete next[card.id]
    }
    cardSubPaths.value = next
    listings.value = { ...listings.value, [card.id]: listing }
    void ensureIcons(listing.entries.slice(0, 60).map((e) => e.path))
    syncWatchedDirsFromListings()
  } catch {
    // ignore missing folder errors
  }
}

async function changeMirrorDirectory(card: CardInstance) {
  const picked = await ipc.pickFolderDialog()
  if (!picked) return
  await store.updateCard(card.id, { config: { ...card.config, targetPath: picked } })
  const next = { ...cardSubPaths.value }
  delete next[card.id]
  cardSubPaths.value = next
  await refreshCardListing({ ...card, config: { ...card.config, targetPath: picked } })
  toast.show('映射目录已更新', 'success')
}

async function submitNewFolder() {
  const name = newFolderDialog.value.name.trim()
  if (!name) {
    toast.show('文件夹名称不能为空', 'warning')
    return
  }
  try {
    const cardId = newFolderDialog.value.cardId
    await ipc.createFolderInCard(cardId, cardSubPaths.value[cardId], name)
    newFolderDialog.value.visible = false
    toast.show(`已创建文件夹「${name}」`, 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function submitRename() {
  const trimmed = renameDialog.value.title.trim()
  if (!trimmed) {
    toast.show('名称不能为空', 'warning')
    return
  }
  try {
    if (renameDialog.value.mode === 'card') {
      await store.updateCard(renameDialog.value.targetIdOrPath, { title: trimmed })
      toast.show('卡片已重命名')
    } else if (renameDialog.value.mode === 'space') {
      await store.renameSpace(renameDialog.value.targetIdOrPath, trimmed)
      toast.show('空间已重命名')
    } else {
      await ipc.renameFileEntry(renameDialog.value.targetIdOrPath, trimmed)
      toast.show('文件已重命名')
    }
    renameDialog.value.visible = false
  } catch (err) {
    toast.show(String(err), 'danger')
  }
}

async function handlePickPlugin(plugin: AddablePlugin) {
  if (!plugin.available) {
    toast.show(`${plugin.name}将在 Phase 4 插件引擎上线后开放`)
    return
  }
  pickerOpen.value = false

  if (plugin.pluginId === 'core.folder-mirror') {
    const picked = await ipc.pickFolderDialog()
    if (!picked) return
    const folderName = picked.split(/[/\\]/).filter(Boolean).pop() || plugin.defaultTitle
    await store.addCard(activeSpaceId.value, plugin.pluginId, folderName, { targetPath: picked })
    toast.show(`已映射目录「${folderName}」`, 'success')
    return
  }

  const sameCount = activeSpaceCards.value.filter(
    (c) => c.pluginId === plugin.pluginId,
  ).length
  const title = sameCount > 0 ? `${plugin.defaultTitle} ${sameCount + 1}` : plugin.defaultTitle
  await store.addCard(activeSpaceId.value, plugin.pluginId, title, {})
  toast.show(`已添加卡片「${title}」`, 'success')
}

// 拖入文件归档与智能护栏反馈
function reportIngestFeedback(summary: IngestSummary) {
  const shortcuts = summary.results.filter((r) => r.action === 'shortcut').length
  const moved = summary.results.filter((r) => r.action === 'moved').length
  const copied = summary.results.filter((r) => r.action === 'copied').length
  const errors = summary.results.filter((r) => r.action === 'error')

  if (errors.length > 0 && shortcuts + moved + copied === 0) {
    toast.show(errors[0].message || '部分文件归档失败', 'danger')
    return
  }
  if (shortcuts > 0 && moved + copied === 0) {
    toast.show(`已为 ${shortcuts} 个应用创建快捷方式`, 'success', 3200)
    return
  }
  const parts: string[] = []
  if (moved > 0) parts.push(`移入 ${moved} 项`)
  if (copied > 0) parts.push(`复制 ${copied} 项`)
  if (shortcuts > 0) parts.push(`创建快捷方式 ${shortcuts} 项`)
  if (parts.length > 0) {
    toast.show(parts.join(' · '), 'success')
  }
}

async function resolveConflict(policy: 'rename' | 'overwrite' | 'skip') {
  const { cardId, subPath, paths, copyMode } = conflictDialog.value
  conflictDialog.value.visible = false
  const summary = await ipc.ingestDroppedPaths(cardId, subPath, paths, copyMode, policy)
  reportIngestFeedback(summary)
}

function registerPluginDropHandler(
  cardId: string,
  handler: ((payload: RichDropPayload) => void | Promise<void>) | null,
) {
  const next = new Set(pluginDropCapableIds.value)
  if (handler) {
    pluginDropHandlers.set(cardId, handler)
    next.add(cardId)
  } else {
    pluginDropHandlers.delete(cardId)
    next.delete(cardId)
  }
  pluginDropCapableIds.value = next
}

function registerPluginActionHandler(
  cardId: string,
  handler: ((actionId: string) => void | Promise<void>) | null,
) {
  if (handler) {
    pluginActionHandlers.set(cardId, handler)
  } else {
    pluginActionHandlers.delete(cardId)
  }
}

function registerPluginSearchHandler(
  cardId: string,
  handler: ((itemId: string) => void | Promise<void>) | null,
) {
  if (handler) {
    pluginSearchHandlers.set(cardId, handler)
  } else {
    pluginSearchHandlers.delete(cardId)
  }
}

function registerPluginNotifyActionHandler(
  cardId: string,
  handler: ((ev: PluginNotifyActionEvent) => void | Promise<void>) | null,
) {
  if (handler) {
    pluginNotifyActionHandlers.set(cardId, handler)
  } else {
    pluginNotifyActionHandlers.delete(cardId)
  }
}

function registerPluginContextMenu(cardId: string, items: PluginContextMenuItem[] | null) {
  const next = { ...pluginContextMenus.value }
  if (items && items.length > 0) {
    next[cardId] = items
  } else {
    delete next[cardId]
  }
  pluginContextMenus.value = next
}

function openPluginPopupMenu(
  x: number,
  y: number,
  items: PluginContextMenuItem[],
  onSelect: (actionId: string) => void | Promise<void>,
) {
  pluginPopupMenu.value = {
    visible: true,
    x,
    y,
    items: toHostContextMenuItems(items),
    onSelect,
  }
}

function onPluginPopupMenuSelect(actionId: string) {
  const cb = pluginPopupMenu.value.onSelect
  pluginPopupMenu.value.visible = false
  pluginPopupMenu.value.onSelect = null
  if (cb) {
    void cb(actionId)
  }
}

function openPluginFormModal(
  options: PluginFormModalOptions,
): Promise<Record<string, string> | null> {
  if (pluginFormDialog.value.resolve) {
    pluginFormDialog.value.resolve(null)
  }
  const initialValues: Record<string, string> = {}
  for (const f of options.fields) {
    if (f.value !== undefined && f.value !== null) {
      initialValues[f.key] = String(f.value)
    } else if (f.type === 'select' && f.options && f.options.length > 0) {
      initialValues[f.key] = f.options[0].value
    } else {
      initialValues[f.key] = ''
    }
  }
  return new Promise((resolve) => {
    pluginFormDialog.value = {
      visible: true,
      options,
      values: initialValues,
      errorMsg: null,
      resolve,
    }
  })
}

function cancelPluginForm() {
  const resolve = pluginFormDialog.value.resolve
  pluginFormDialog.value = {
    visible: false,
    options: null,
    values: {},
    errorMsg: null,
    resolve: null,
  }
  resolve?.(null)
}

function submitPluginForm() {
  const opts = pluginFormDialog.value.options
  if (!opts) {
    cancelPluginForm()
    return
  }
  for (const field of opts.fields) {
    const val = (pluginFormDialog.value.values[field.key] ?? '').trim()
    if (field.required && !val) {
      pluginFormDialog.value.errorMsg = `请填写「${field.label}」`
      return
    }
  }
  const result: Record<string, string> = {}
  for (const field of opts.fields) {
    result[field.key] = pluginFormDialog.value.values[field.key] ?? ''
  }
  const resolve = pluginFormDialog.value.resolve
  pluginFormDialog.value = {
    visible: false,
    options: null,
    values: {},
    errorMsg: null,
    resolve: null,
  }
  resolve?.(result)
}

function hitTestPluginDropAtLogical(x: number, y: number): string | null {
  const el = document.elementFromPoint(x, y)
  const pluginEl = el?.closest('[data-plugin-drop-id]') as HTMLElement | null
  return pluginEl?.dataset.pluginDropId ?? null
}

function hitTestDropCardAtLogical(x: number, y: number): string | null {
  const el = document.elementFromPoint(x, y)
  const cardEl = el?.closest('[data-card-drop-id]') as HTMLElement | null
  return cardEl?.dataset.cardDropId ?? null
}

function hitTestSpaceTabAtLogical(x: number, y: number): string | null {
  const el = document.elementFromPoint(x, y)
  const spaceEl = el?.closest('[data-space-drop-id]') as HTMLElement | null
  return spaceEl?.dataset.spaceDropId ?? null
}

function hitTestDropTarget(physX: number, physY: number, kind: string): string | null {
  const dpr = window.devicePixelRatio || 1
  const lx = physX / dpr
  const ly = physY / dpr
  const pluginHit = hitTestPluginDropAtLogical(lx, ly)
  if (pluginHit && pluginDropHandlers.has(pluginHit)) {
    return pluginHit
  }
  if (kind === 'files') {
    const exactCard = hitTestDropCardAtLogical(lx, ly)
    if (exactCard) return exactCard
    const fallback = activeSpaceCards.value.find(
      (c) => c.pluginId === 'core.pocket-group' || c.pluginId === 'core.folder-mirror',
    )
    if (fallback) return fallback.id
  }
  const pluginFallback = activeSpaceCards.value.find((c) => pluginDropHandlers.has(c.id))
  return pluginFallback?.id ?? null
}

function scheduleSpaceAutoSwitch(spaceId: string | null) {
  if (!spaceId || spaceId === activeSpaceId.value) {
    window.clearTimeout(spaceAutoSwitchTimer)
    spaceAutoSwitchTargetId = null
    return
  }
  if (spaceAutoSwitchTargetId === spaceId) return
  window.clearTimeout(spaceAutoSwitchTimer)
  spaceAutoSwitchTargetId = spaceId
  spaceAutoSwitchTimer = window.setTimeout(async () => {
    spaceAutoSwitchTargetId = null
    await store.setActiveSpace(spaceId)
    await nextTick()
    await refreshAllVisibleCards()
    if (internalFileDrag.value && internalFileDrag.value.hoverSpaceId === spaceId) {
      internalFileDrag.value = {
        ...internalFileDrag.value,
        hoverSpaceId: null,
      }
    }
    if (externalHoverSpaceId.value === spaceId) {
      externalHoverSpaceId.value = null
    }
  }, 320)
}

function findFirstDropCardInSpace(spaceId: string, allowFileCards = true): CardInstance | undefined {
  if (allowFileCards) {
    const fileCard = store.state.workspace.cards.find(
      (c) =>
        c.spaceId === spaceId &&
        (c.pluginId === 'core.pocket-group' || c.pluginId === 'core.folder-mirror'),
    )
    if (fileCard) return fileCard
  }
  return store.state.workspace.cards.find((c) => {
    if (c.spaceId !== spaceId || store.state.disabledPlugins.includes(c.pluginId)) {
      return false
    }
    if (pluginDropHandlers.has(c.id)) return true
    const info = installedPlugins.value.find((p) => p.manifest.id === c.pluginId)
    return Boolean(info?.enabled && info.manifest.permissions.includes('drag'))
  })
}

async function dropPathsIntoCard(targetCardId: string, paths: string[], copyMode: boolean) {
  if (!targetCardId || paths.length === 0) return
  const subPath = cardSubPaths.value[targetCardId]
  const summary = await ipc.ingestDroppedPaths(targetCardId, subPath, paths, copyMode, 'ask')
  if (summary.conflicts.length > 0) {
    conflictDialog.value = {
      visible: true,
      cardId: targetCardId,
      subPath,
      paths,
      copyMode,
      conflicts: summary.conflicts,
    }
  }
  reportIngestFeedback(summary)
  void refreshAllVisibleCards()
}

function onPluginDragStart(cardId: string, payload: PluginDragStartPayload) {
  const isText = payload.dragKind === 'text'
  const filePath = payload.filePath || ''
  const fileName = filePath.split(/[/\\]/).pop() || payload.title
  const extIdx = fileName.lastIndexOf('.')
  internalFileDrag.value = {
    sourceCardId: cardId,
    sourceSpaceId: activeSpaceId.value,
    entry: {
      name: payload.title,
      fileName,
      path: filePath,
      isDir: Boolean(payload.isDir),
      sizeBytes: 0,
      modifiedMs: Date.now(),
      extension:
        !isText && !payload.isDir && extIdx > 0 ? fileName.slice(extIdx + 1).toLowerCase() : '',
    },
    viewMode: 'list',
    x: payload.clientX - payload.offsetX,
    y: payload.clientY - payload.offsetY,
    offsetX: payload.offsetX,
    offsetY: payload.offsetY,
    width: payload.width,
    height: payload.height,
    defaultCopy: true,
    dragKind: payload.dragKind,
    textContent: payload.textContent,
    htmlContent: payload.htmlContent,
    previewUrl: payload.previewUrl,
    targetCardId: null,
    hoverSpaceId: null,
    handedOffToOs: false,
  }
  fileDragging.value = true
}

function onCardFileDragStart(payload: {
  cardId: string
  entry: FileEntry
  viewMode: 'grid' | 'list'
  clientX: number
  clientY: number
  offsetX: number
  offsetY: number
  width: number
  height: number
}) {
  internalFileDrag.value = {
    sourceCardId: payload.cardId,
    sourceSpaceId: activeSpaceId.value,
    entry: payload.entry,
    viewMode: payload.viewMode,
    x: payload.clientX - payload.offsetX,
    y: payload.clientY - payload.offsetY,
    offsetX: payload.offsetX,
    offsetY: payload.offsetY,
    width: payload.width,
    height: payload.height,
    defaultCopy: false,
    dragKind: 'file',
    targetCardId: null,
    hoverSpaceId: null,
    handedOffToOs: false,
  }
  fileDragging.value = true
}

function triggerExternalFileDrag(paths: string[]) {
  void ipc
    .startExternalFileDrag(paths)
    .catch((err) => {
      toast.show(String(err), 'danger')
    })
    .finally(() => {
      void refreshAllVisibleCards()
    })
}

function triggerExternalTextDrag(text: string, html?: string) {
  void ipc.startExternalTextDrag(text, html).catch((err) => {
    toast.show(String(err), 'danger')
  })
}

// 长按或拖动空间标签页调整前后顺序
function onSpacePointerDown(e: PointerEvent, space: SpaceTab) {
  if (e.button !== 0) return
  pendingSpace = space
  spaceDragStartX = e.clientX
  spaceDragStartY = e.clientY
  didSpaceDragMove = false
  if (store.state.workspace.spaces.length < 2) return
  window.clearTimeout(spaceDragArmTimer)
  spaceDragArmTimer = window.setTimeout(() => {
    if (!pendingSpace || pendingSpace.id !== space.id) return
    activateSpaceDrag(pendingSpace, spaceDragStartX)
  }, 180)
}

function activateSpaceDrag(space: SpaceTab, clientX: number) {
  const el = spaceElMap.get(space.id)
  draggingSpaceId.value = space.id
  previewSpaceOrderIds.value = store.state.workspace.spaces.map((s) => s.id)
  if (el) {
    const rect = el.getBoundingClientRect()
    spaceGhostOffsetX = clientX - rect.left
    spaceGhost.value = {
      name: space.name,
      x: clientX - spaceGhostOffsetX,
      y: rect.top,
      width: rect.width,
      height: rect.height,
    }
  }
}

// 长按或拖动卡片标题排序（带物理跟随浮层）
function onCardHeaderPointerDown(e: PointerEvent, card: CardInstance) {
  if (e.button !== 0 || searchQuery.value.trim().length > 0) return
  pendingCard = card
  dragStartX = e.clientX
  dragStartY = e.clientY
  window.clearTimeout(dragArmTimer)
  dragArmTimer = window.setTimeout(() => {
    if (!pendingCard) return
    activateCardDrag(pendingCard, dragStartX, dragStartY)
  }, 190)
}

function activateCardDrag(card: CardInstance, clientX: number, clientY: number) {
  const el = cardElMap.get(card.id)
  draggingCardId.value = card.id
  cardDragHoverSpaceId.value = null
  previewOrderIds.value = activeSpaceCards.value.map((c) => c.id)
  if (el) {
    const rect = el.getBoundingClientRect()
    cardGhostOffsetX = clientX - rect.left
    cardGhostOffsetY = clientY - rect.top
    cardGhost.value = {
      title: card.title,
      x: rect.left,
      y: rect.top,
      width: rect.width,
      height: Math.min(rect.height, 92),
    }
  }
}

function onGlobalPointerMove(e: PointerEvent) {
  if (pendingRecentDrag && !internalFileDrag.value) {
    const dist = Math.hypot(
      e.clientX - pendingRecentDrag.downX,
      e.clientY - pendingRecentDrag.downY,
    )
    if (dist > 6) {
      const { cardId, viewMode, item, el } = pendingRecentDrag
      pendingRecentDrag = null
      recentDidDrag = true
      const rect = el.getBoundingClientRect()
      const fileName = item.path.split(/[/\\]/).pop() || item.name
      const extIdx = fileName.lastIndexOf('.')
      internalFileDrag.value = {
        sourceCardId: cardId,
        sourceSpaceId: activeSpaceId.value,
        entry: {
          name: item.name,
          fileName,
          path: item.path,
          isDir: item.isDir,
          sizeBytes: 0,
          modifiedMs: item.openedAtMs,
          extension: !item.isDir && extIdx > 0 ? fileName.slice(extIdx + 1).toLowerCase() : '',
        },
        viewMode,
        x: rect.left,
        y: rect.top,
        offsetX: e.clientX - rect.left,
        offsetY: e.clientY - rect.top,
        width: rect.width,
        height: rect.height,
        defaultCopy: true,
        targetCardId: null,
        hoverSpaceId: null,
        handedOffToOs: false,
      }
      fileDragging.value = true
    }
  }

  if (internalFileDrag.value && !internalFileDrag.value.handedOffToOs) {
    const drag = internalFileDrag.value
    if ((e.buttons & 1) === 0) {
      void onGlobalPointerUp()
      return
    }

    const leavingLeft = store.state.dockSide === 'right' && e.clientX <= 8
    const leavingRight = store.state.dockSide === 'left' && e.clientX >= window.innerWidth - 8
    const leavingEdge =
      leavingLeft || leavingRight || e.clientY <= 4 || e.clientY >= window.innerHeight - 4

    if (leavingEdge) {
      const dragKind = drag.dragKind ?? 'file'
      const dragPaths = [drag.entry.path]
      const dragText = drag.textContent ?? ''
      const dragHtml = drag.htmlContent
      scheduleSpaceAutoSwitch(null)
      internalFileDrag.value = { ...drag, handedOffToOs: true }
      internalFileDrag.value = null
      fileDragging.value = false
      if (dragKind === 'text') {
        triggerExternalTextDrag(dragText, dragHtml)
      } else {
        triggerExternalFileDrag(dragPaths)
      }
      return
    }

    const allowFileCards = drag.dragKind !== 'text'
    const hoveredSpace = hitTestSpaceTabAtLogical(e.clientX, e.clientY)
    const nextHoverSpace =
      hoveredSpace && hoveredSpace !== activeSpaceId.value ? hoveredSpace : null
    scheduleSpaceAutoSwitch(nextHoverSpace)

    let nextTargetCard: string | null = null
    if (!nextHoverSpace) {
      const hitPlugin = hitTestPluginDropAtLogical(e.clientX, e.clientY)
      if (hitPlugin && hitPlugin !== drag.sourceCardId && pluginDropHandlers.has(hitPlugin)) {
        nextTargetCard = hitPlugin
      } else if (allowFileCards) {
        const hitCard = hitTestDropCardAtLogical(e.clientX, e.clientY)
        if (hitCard && hitCard !== drag.sourceCardId) {
          nextTargetCard = hitCard
        }
      }
    }

    internalFileDrag.value = {
      ...drag,
      x: e.clientX - drag.offsetX,
      y: e.clientY - drag.offsetY,
      hoverSpaceId: nextHoverSpace,
      targetCardId: nextTargetCard,
    }
    return
  }

  if (pendingSpace || draggingSpaceId.value) {
    if (!draggingSpaceId.value && pendingSpace) {
      const dist = Math.hypot(e.clientX - spaceDragStartX, e.clientY - spaceDragStartY)
      if (dist > 6 && store.state.workspace.spaces.length >= 2) {
        window.clearTimeout(spaceDragArmTimer)
        activateSpaceDrag(pendingSpace, e.clientX)
      }
      return
    }
    const activeSpaceDragId = draggingSpaceId.value
    const currentSpaceIds = previewSpaceOrderIds.value
    if (!activeSpaceDragId || !currentSpaceIds) return
    didSpaceDragMove = true
    if (spaceGhost.value) {
      spaceGhost.value = {
        ...spaceGhost.value,
        x: e.clientX - spaceGhostOffsetX,
      }
    }
    const withoutActive = currentSpaceIds.filter((id) => id !== activeSpaceDragId)
    let insertIdx = withoutActive.length
    for (let i = 0; i < withoutActive.length; i++) {
      const el = spaceElMap.get(withoutActive[i])
      if (!el) continue
      const rect = el.getBoundingClientRect()
      if (e.clientX < rect.left + rect.width / 2) {
        insertIdx = i
        break
      }
    }
    withoutActive.splice(insertIdx, 0, activeSpaceDragId)
    if (withoutActive.join(',') !== currentSpaceIds.join(',')) {
      previewSpaceOrderIds.value = withoutActive
    }
    return
  }

  if (!pendingCard && !draggingCardId.value) return

  if (!draggingCardId.value && pendingCard) {
    const dist = Math.hypot(e.clientX - dragStartX, e.clientY - dragStartY)
    if (dist > 6) {
      window.clearTimeout(dragArmTimer)
      activateCardDrag(pendingCard, e.clientX, e.clientY)
    }
    return
  }

  const activeId = draggingCardId.value
  const currentIds = previewOrderIds.value
  if (!activeId || !currentIds) return

  if (cardGhost.value) {
    cardGhost.value = {
      ...cardGhost.value,
      x: e.clientX - cardGhostOffsetX,
      y: e.clientY - cardGhostOffsetY,
    }
  }

  const hoveredSpace = hitTestSpaceTabAtLogical(e.clientX, e.clientY)
  if (hoveredSpace && hoveredSpace !== activeSpaceId.value) {
    cardDragHoverSpaceId.value = hoveredSpace
    return
  }
  cardDragHoverSpaceId.value = null

  const withoutActive = currentIds.filter((id) => id !== activeId)
  let insertIdx = withoutActive.length
  for (let i = 0; i < withoutActive.length; i++) {
    const el = cardElMap.get(withoutActive[i])
    if (!el) continue
    const rect = el.getBoundingClientRect()
    if (e.clientY < rect.top + rect.height / 2) {
      insertIdx = i
      break
    }
  }
  withoutActive.splice(insertIdx, 0, activeId)
  if (withoutActive.join(',') !== currentIds.join(',')) {
    previewOrderIds.value = withoutActive
  }
}

async function onGlobalPointerUp() {
  pendingRecentDrag = null

  if (internalFileDrag.value) {
    const drag = internalFileDrag.value
    scheduleSpaceAutoSwitch(null)
    internalFileDrag.value = null
    fileDragging.value = false
    if (drag.handedOffToOs) return

    const copyMode = drag.defaultCopy ? true : ctrlHeld.value
    const allowFileCards = drag.dragKind !== 'text'
    const buildPluginDrop = (): RichDropPayload => ({
      type: 'drop',
      position: { x: drag.x, y: drag.y },
      kind: drag.dragKind === 'text' ? 'text' : 'files',
      paths: drag.dragKind === 'text' ? [] : [drag.entry.path],
      text: drag.textContent ?? null,
      html: drag.htmlContent ?? null,
      url: null,
      imageSrc: null,
      stagedImagePath: null,
    })

    if (drag.targetCardId && drag.targetCardId !== drag.sourceCardId) {
      const pluginHandler = pluginDropHandlers.get(drag.targetCardId)
      if (pluginHandler) {
        await pluginHandler(buildPluginDrop())
      } else if (allowFileCards) {
        await dropPathsIntoCard(drag.targetCardId, [drag.entry.path], copyMode)
      }
      return
    }
    if (drag.hoverSpaceId && drag.hoverSpaceId !== activeSpaceId.value) {
      const targetCard = findFirstDropCardInSpace(drag.hoverSpaceId, allowFileCards)
      if (!targetCard) {
        toast.show(
          allowFileCards ? '目标空间暂无收纳或暂存卡片' : '目标空间暂无可接收文本的暂存篮卡片',
          'danger',
        )
        return
      }
      if (targetCard.id !== drag.sourceCardId) {
        await store.setActiveSpace(drag.hoverSpaceId)
        await nextTick()
        const pluginHandler = pluginDropHandlers.get(targetCard.id)
        if (pluginHandler) {
          await pluginHandler(buildPluginDrop())
        } else if (allowFileCards) {
          await dropPathsIntoCard(targetCard.id, [drag.entry.path], copyMode)
        }
      }
      return
    }
    return
  }

  if (pendingSpace || draggingSpaceId.value) {
    window.clearTimeout(spaceDragArmTimer)
    const clickedSpace = pendingSpace
    const draggedSpaceId = draggingSpaceId.value
    const finalSpaceOrder = previewSpaceOrderIds.value

    pendingSpace = null
    draggingSpaceId.value = null
    spaceGhost.value = null

    if (draggedSpaceId && finalSpaceOrder) {
      const originalSpaceOrder = store.state.workspace.spaces.map((s) => s.id)
      if (finalSpaceOrder.join(',') !== originalSpaceOrder.join(',')) {
        await store.reorderSpaces(finalSpaceOrder)
        window.setTimeout(() => {
          if (!draggingSpaceId.value) previewSpaceOrderIds.value = null
        }, 450)
        return
      }
      previewSpaceOrderIds.value = null
      return
    }

    previewSpaceOrderIds.value = null
    if (clickedSpace && !didSpaceDragMove) {
      await store.setActiveSpace(clickedSpace.id)
    }
    return
  }

  window.clearTimeout(dragArmTimer)
  const draggedId = draggingCardId.value
  const targetSpaceId = cardDragHoverSpaceId.value
  const finalOrder = previewOrderIds.value

  pendingCard = null
  draggingCardId.value = null
  cardDragHoverSpaceId.value = null
  cardGhost.value = null

  if (draggedId && targetSpaceId && targetSpaceId !== activeSpaceId.value) {
    const movedCard = store.state.workspace.cards.find((c) => c.id === draggedId)
    const prevSpaceId = movedCard?.spaceId ?? activeSpaceId.value
    const targetSpace = store.state.workspace.spaces.find((s) => s.id === targetSpaceId)
    previewOrderIds.value = null
    if (movedCard && targetSpace) {
      await store.updateCard(draggedId, { spaceId: targetSpaceId })
      void refreshAllVisibleCards()
      toast.show(`已将「${movedCard.title}」移入「${targetSpace.name}」`, 'success', 5000, {
        label: '撤回',
        onClick: async () => {
          await store.updateCard(draggedId, { spaceId: prevSpaceId })
          void refreshAllVisibleCards()
          toast.show(`已撤回移入「${targetSpace.name}」`, 'success')
        },
      })
    }
    return
  }

  if (draggedId && finalOrder) {
    const originalOrder = store.state.workspace.cards
      .filter((c) => c.spaceId === activeSpaceId.value)
      .map((c) => c.id)
    if (finalOrder.join(',') !== originalOrder.join(',')) {
      await store.reorderCards(activeSpaceId.value, finalOrder)
      window.setTimeout(() => {
        if (!draggingCardId.value) previewOrderIds.value = null
      }, 450)
      return
    }
    previewOrderIds.value = null
    return
  }

  previewOrderIds.value = null
}

function togglePin() {
  const next = !store.state.drawerPinned
  void store.setDrawerPinned(next)
  toast.show(next ? '已钉住侧栏，移开鼠标不会自动收起' : '已取消钉住')
}

function handleOutsidePicker(e: PointerEvent) {
  if (!pickerOpen.value) return
  if (pickerEl.value && !pickerEl.value.contains(e.target as Node)) {
    pickerOpen.value = false
  }
}

function handleKeydown(e: KeyboardEvent) {
  ctrlHeld.value = e.ctrlKey
  if (
    (e.ctrlKey && e.key.toLowerCase() === 'k') ||
    (e.key === '/' && document.activeElement?.tagName !== 'INPUT')
  ) {
    e.preventDefault()
    searchInputRef.value?.focus()
    return
  }
  if (e.key === 'Escape') {
    if (pickerOpen.value) {
      pickerOpen.value = false
      return
    }
    if (conflictDialog.value.visible) {
      conflictDialog.value.visible = false
      return
    }
    if (newSpaceDialog.value.visible) {
      newSpaceDialog.value.visible = false
      return
    }
    if (newFolderDialog.value.visible) {
      newFolderDialog.value.visible = false
      return
    }
    if (renameDialog.value.visible) {
      renameDialog.value.visible = false
      return
    }
    if (editMode.value) {
      editMode.value = false
      return
    }
    if (
      !store.state.drawerPinned &&
      !cardMenu.value.visible &&
      !fileMenu.value.visible &&
      !spaceMenu.value.visible
    ) {
      void store.closeDrawer()
    }
  }
}

function handleKeyup(e: KeyboardEvent) {
  ctrlHeld.value = e.ctrlKey
}

async function handleRestoreBackup(backupId: string) {
  recoveryBusy.value = true
  try {
    await store.restoreBackup(backupId)
    toast.show('已成功从历史快照恢复配置', 'success')
  } catch (err) {
    toast.show(String(err), 'danger')
  } finally {
    recoveryBusy.value = false
  }
}

async function handleDismissRecovery() {
  recoveryBusy.value = true
  try {
    await store.dismissRecovery()
    toast.show('已使用默认配置重建并更新校验清单')
  } finally {
    recoveryBusy.value = false
  }
}

let unlistenDir: (() => void) | null = null
let unlistenRecent: (() => void) | null = null
let unlistenPlugins: (() => void) | null = null
let unlistenDrop: (() => void) | null = null
let unlistenPluginSearch: (() => void) | null = null
let unlistenPluginNotifyAction: (() => void) | null = null

onMounted(async () => {
  await store.init()
  await Promise.all([refreshAllVisibleCards(), refreshInstalledPlugins()])

  unlistenDir = await ipc.onDirChanged(() => {
    void refreshAllVisibleCards()
  })
  unlistenRecent = await ipc.onRecentChanged(() => {
    void refreshRecent()
  })
  unlistenPlugins = await ipc.onPluginsChanged(() => {
    clearPluginCache()
    void refreshInstalledPlugins()
  })
  unlistenPluginSearch = await ipc.onPluginSearchExecute((ev) => {
    const handler = pluginSearchHandlers.get(ev.cardId)
    if (handler) {
      void handler(ev.itemId)
    }
  })
  unlistenPluginNotifyAction = await ipc.onPluginNotifyAction((ev) => {
    if (ev.cardId) {
      const handler = pluginNotifyActionHandlers.get(ev.cardId)
      if (handler) {
        void handler(ev)
      }
      return
    }
    for (const c of store.state.workspace.cards) {
      if (c.pluginId === ev.pluginId) {
        const handler = pluginNotifyActionHandlers.get(c.id)
        if (handler) {
          void handler(ev)
        }
      }
    }
  })
  unlistenDrop = await ipc.onDrawerRichDrop(async (payload) => {
    if (payload.type === 'enter' || payload.type === 'over') {
      dragActive.value = true
      const dpr = window.devicePixelRatio || 1
      const hoveredSpace = hitTestSpaceTabAtLogical(
        payload.position.x / dpr,
        payload.position.y / dpr,
      )
      externalHoverSpaceId.value =
        hoveredSpace && hoveredSpace !== activeSpaceId.value ? hoveredSpace : null
      scheduleSpaceAutoSwitch(externalHoverSpaceId.value)
      dragTargetCardId.value = externalHoverSpaceId.value
        ? null
        : hitTestDropTarget(payload.position.x, payload.position.y, payload.kind)
    } else if (payload.type === 'leave') {
      dragActive.value = false
      dragTargetCardId.value = null
      externalHoverSpaceId.value = null
      scheduleSpaceAutoSwitch(null)
    } else if (payload.type === 'drop') {
      const dpr = window.devicePixelRatio || 1
      const droppedSpace = hitTestSpaceTabAtLogical(
        payload.position.x / dpr,
        payload.position.y / dpr,
      )
      let targetId =
        hitTestDropTarget(payload.position.x, payload.position.y, payload.kind) ??
        dragTargetCardId.value
      dragActive.value = false
      dragTargetCardId.value = null
      externalHoverSpaceId.value = null
      scheduleSpaceAutoSwitch(null)

      if (droppedSpace && droppedSpace !== activeSpaceId.value) {
        const allowFileCards = payload.kind === 'files' && payload.paths.length > 0
        const spaceCard = findFirstDropCardInSpace(droppedSpace, allowFileCards)
        if (spaceCard) {
          await store.setActiveSpace(droppedSpace)
          await nextTick()
          targetId = spaceCard.id
        } else {
          toast.show(
            allowFileCards ? '目标空间暂无收纳或暂存卡片' : '目标空间暂无可接收图片/文本的暂存篮',
            'danger',
          )
          return
        }
      }
      if (!targetId) return

      const pluginHandler = pluginDropHandlers.get(targetId)
      if (pluginHandler) {
        await pluginHandler(payload)
        return
      }
      if (payload.paths.length === 0) return

      const copyMode = store.state.defaultCopyOnDrop || ctrlHeld.value
      await dropPathsIntoCard(targetId, payload.paths, copyMode)
    }
  })

  window.addEventListener('keydown', handleKeydown)
  window.addEventListener('keyup', handleKeyup)
  window.addEventListener('pointerdown', handleOutsidePicker)
  window.addEventListener('pointermove', onGlobalPointerMove)
  window.addEventListener('pointerup', onGlobalPointerUp)
  window.addEventListener('pointercancel', onGlobalPointerUp)
})

onBeforeUnmount(() => {
  window.clearTimeout(dragArmTimer)
  window.clearTimeout(openAnimTimer)
  window.clearTimeout(openRefreshTimer)
  window.clearTimeout(spaceDragArmTimer)
  window.clearTimeout(spaceAutoSwitchTimer)
  window.clearTimeout(recentTooltipTimer)
  unlistenDir?.()
  unlistenRecent?.()
  unlistenPlugins?.()
  unlistenDrop?.()
  unlistenPluginSearch?.()
  unlistenPluginNotifyAction?.()
  window.removeEventListener('keydown', handleKeydown)
  window.removeEventListener('keyup', handleKeyup)
  window.removeEventListener('pointerdown', handleOutsidePicker)
  window.removeEventListener('pointermove', onGlobalPointerMove)
  window.removeEventListener('pointerup', onGlobalPointerUp)
  window.removeEventListener('pointercancel', onGlobalPointerUp)
  store.dispose()
})
</script>

<template>
  <div class="h-full w-full overflow-hidden">
    <aside
      ref="drawerAsideEl"
      class="flex h-full w-full flex-col overflow-hidden rounded-none border-y-0 will-change-transform transition-transform duration-140 ease-[cubic-bezier(0.16,1,0.3,1)]"
      :class="[
        store.state.dockSide === 'right'
          ? 'border-l border-r-0 border-[var(--sp-drawer-border)]'
          : 'border-r border-l-0 border-[var(--sp-drawer-border)]',
        panelVisible
          ? 'translate-x-0'
          : store.state.dockSide === 'right'
            ? 'translate-x-full'
            : '-translate-x-full',
      ]"
      :style="{ background: 'var(--sp-drawer-panel-bg)' }"
    >
      <!-- 顶部栏 -->
      <header class="flex h-12 shrink-0 items-center justify-between px-3.5 pt-1">
        <div class="flex items-center gap-2">
          <SidePocketMark :size="20" />
          <span class="text-[14px] font-semibold tracking-tight text-[var(--sp-text-primary)]">
            SidePocket
          </span>
        </div>

        <div class="flex items-center gap-1">
          <button
            v-if="editMode"
            type="button"
            class="mr-0.5 inline-flex h-7 items-center gap-1 rounded-[var(--sp-radius-control)] bg-[var(--sp-accent)] px-2.5 text-[11px] font-medium text-white transition-opacity hover:opacity-90 cursor-pointer"
            @click="editMode = false; pickerOpen = false"
          >
            <Check class="h-3 w-3" />
            <span>完成</span>
          </button>
          <SpIconButton
            v-else
            label="整理空间与卡片"
            @click="editMode = true"
          >
            <SlidersHorizontal class="h-3.5 w-3.5" />
          </SpIconButton>
          <SpIconButton label="显示桌面" @click="onDesktopButtonClick($event)">
            <Monitor class="h-3.5 w-3.5" />
          </SpIconButton>
          <SpIconButton
            :label="store.state.drawerPinned ? '取消钉住' : '钉住侧栏'"
            :active="store.state.drawerPinned"
            @click="togglePin"
          >
            <PinOff v-if="store.state.drawerPinned" class="h-3.5 w-3.5" />
            <Pin v-else class="h-3.5 w-3.5" />
          </SpIconButton>
          <SpIconButton label="打开设置" @click="store.openSettings()">
            <Settings class="h-3.5 w-3.5" />
          </SpIconButton>
        </div>
      </header>

      <!-- 空间标签 + 搜索（编辑模式下展示新建空间与添加卡片操作栏，日常免误触） -->
      <div class="shrink-0 space-y-2.5 px-3.5 pb-2.5">
        <div class="flex w-full items-center gap-1 overflow-x-auto rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-[3px] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
          <TransitionGroup
            :css="Boolean(draggingSpaceId)"
            :name="draggingSpaceId ? 'sp-sort' : undefined"
            tag="div"
            class="flex items-center gap-1"
            :class="{ 'sp-sort-active': Boolean(draggingSpaceId) }"
          >
            <button
              v-for="space in orderedSpaces"
              :key="space.id"
              :ref="(el) => setSpaceRef(space.id, el)"
              :data-space-drop-id="space.id"
              type="button"
              class="shrink-0 rounded-[6px] px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer touch-none"
              :class="[
                draggingSpaceId === space.id
                  ? 'border border-dashed border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)] opacity-45'
                  : internalFileDrag?.hoverSpaceId === space.id ||
                      externalHoverSpaceId === space.id ||
                      cardDragHoverSpaceId === space.id
                    ? 'bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)] ring-1 ring-[var(--sp-accent)]'
                    : activeSpaceId === space.id
                      ? 'bg-[var(--sp-surface-elevated)] text-[var(--sp-text-primary)] shadow-sm'
                      : 'text-[var(--sp-text-secondary)] hover:text-[var(--sp-text-primary)]',
              ]"
              @pointerdown="onSpacePointerDown($event, space)"
              @contextmenu.prevent="openSpaceContextMenu(space.id, $event)"
            >
              {{ space.name }}
            </button>
          </TransitionGroup>
          <button
            v-if="editMode"
            type="button"
            aria-label="新建空间"
            class="flex h-6 w-6 shrink-0 items-center justify-center rounded-[5px] text-[var(--sp-text-muted)] transition-colors hover:bg-[var(--sp-surface-subtle-hover)] hover:text-[var(--sp-text-primary)] cursor-pointer"
            @click="newSpaceDialog = { visible: true, name: '' }"
          >
            <Plus class="h-3 w-3" />
          </button>
        </div>

        <SpInput
          ref="searchInputRef"
          v-model="searchQuery"
          placeholder="搜索文件或卡片..."
          shortcut-hint="Ctrl K"
        >
          <template #prefix>
            <Search class="h-3.5 w-3.5" />
          </template>
        </SpInput>

        <div
          v-if="editMode"
          ref="pickerEl"
          class="relative flex items-center justify-between gap-2 rounded-[var(--sp-radius-control)] border border-[var(--sp-accent)]/35 bg-[var(--sp-accent-soft)] px-2.5 py-1.5"
        >
          <span class="text-[11px] font-medium text-[var(--sp-accent-text)]">
            整理模式 · 长按可调整顺序
          </span>

          <button
            type="button"
            class="inline-flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-[6px] border border-[var(--sp-card-border)] bg-[var(--sp-surface-elevated)] px-2 text-[11px] font-medium text-[var(--sp-text-primary)] transition-colors hover:bg-[var(--sp-surface-subtle-hover)] cursor-pointer"
            @click="pickerOpen = !pickerOpen"
          >
            <Plus class="h-3 w-3" />
            <span>添加卡片</span>
          </button>

          <Transition
            enter-active-class="transition duration-150 ease-out"
            enter-from-class="opacity-0 -translate-y-1 scale-95"
            enter-to-class="opacity-100 translate-y-0 scale-100"
            leave-active-class="transition duration-100 ease-in"
            leave-from-class="opacity-100 translate-y-0 scale-100"
            leave-to-class="opacity-0 -translate-y-1 scale-95"
          >
            <div
              v-if="pickerOpen"
              class="sp-popover-surface absolute right-0 top-full z-40 mt-1.5 w-[264px] space-y-1 rounded-[var(--sp-radius-card)] p-1.5"
            >
              <div class="px-2 py-1 text-[10.5px] font-semibold text-[var(--sp-text-muted)]">
                添加新卡片
              </div>
              <button
                v-for="plugin in addablePlugins"
                :key="plugin.pluginId"
                type="button"
                class="flex w-full items-start gap-2.5 rounded-[var(--sp-radius-control)] px-2 py-2 text-left transition-colors cursor-pointer"
                :class="
                  plugin.available
                    ? 'hover:bg-[var(--sp-surface-subtle-hover)]'
                    : 'opacity-55 hover:bg-[var(--sp-surface-subtle)]'
                "
                @click="handlePickPlugin(plugin)"
              >
                <span
                  class="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-md"
                  :class="
                    plugin.available
                      ? 'bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)]'
                      : 'bg-[var(--sp-surface-subtle)] text-[var(--sp-text-muted)]'
                  "
                >
                  <component :is="plugin.icon" class="h-3.5 w-3.5" />
                </span>
                <span class="min-w-0 flex-1">
                  <span class="flex items-center justify-between gap-1">
                    <span class="text-xs font-medium text-[var(--sp-text-primary)]">
                      {{ plugin.name }}
                    </span>
                  </span>
                  <span class="mt-0.5 block text-[10.5px] leading-snug text-[var(--sp-text-muted)]">
                    {{ plugin.desc }}
                  </span>
                </span>
              </button>
            </div>
          </Transition>
        </div>
      </div>

      <!-- 卡片列表区域（按空间保活，避免切换空间/折叠/搜索时外部插件反复重载闪烁） -->
      <SpScrollArea>
        <div
          v-for="space in store.state.workspace.spaces"
          v-show="space.id === activeSpaceId"
          :key="space.id"
        >
          <TransitionGroup
            :css="Boolean(draggingCardId && space.id === activeSpaceId)"
            :name="draggingCardId && space.id === activeSpaceId ? 'sp-sort' : undefined"
            tag="div"
            class="space-y-2.5 px-3.5 pb-3.5"
            :class="{ 'sp-sort-active': Boolean(draggingCardId && space.id === activeSpaceId) }"
          >
            <section
              v-for="card in cardsForSpace(space.id)"
              v-show="cardMatchesSearch(card)"
              :key="card.id"
              :ref="(el) => setCardRef(card.id, el)"
              :data-card-drop-id="
                card.pluginId === 'core.pocket-group' || card.pluginId === 'core.folder-mirror'
                  ? card.id
                  : undefined
              "
              :data-plugin-drop-id="pluginDropCapableIds.has(card.id) ? card.id : undefined"
              class="sp-glass-card relative rounded-[var(--sp-radius-card)] p-3"
              :class="[
                draggingCardId === card.id
                  ? 'border-dashed border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] opacity-35'
                  : '',
                (dragActive && dragTargetCardId === card.id) ||
                internalFileDrag?.targetCardId === card.id
                  ? 'border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] ring-1 ring-[var(--sp-accent)]'
                  : '',
              ]"
              @contextmenu="openCardContextMenu($event, card.id)"
            >
            <!-- 拖放悬浮指示徽标 -->
            <div
              v-if="
                (dragActive && dragTargetCardId === card.id) ||
                internalFileDrag?.targetCardId === card.id
              "
              class="pointer-events-none mb-2 flex items-center justify-center rounded-md bg-[var(--sp-accent)] px-2 py-1 text-[11px] font-medium text-white"
            >
              {{
                pluginDropCapableIds.has(card.id)
                  ? '松手存入此卡片'
                  : internalFileDrag
                    ? internalFileDrag.defaultCopy || ctrlHeld
                      ? '松手复制到此分组'
                      : '松手移入此分组'
                    : store.state.defaultCopyOnDrop || ctrlHeld
                      ? '松手复制到此处'
                      : '松手移入此处'
              }}
            </div>

            <!-- 极简卡片头部：仅点击左侧箭头折叠，右侧放置子目录返回上一级 -->
            <div
              class="flex items-center justify-between gap-2 touch-none"
              :class="draggingCardId === card.id ? 'cursor-grabbing' : 'cursor-grab'"
              @pointerdown="onCardHeaderPointerDown($event, card)"
            >
              <div class="flex min-w-0 items-center gap-1.5">
                <button
                  type="button"
                  :aria-label="card.collapsed ? '展开卡片' : '收起卡片'"
                  class="flex h-5 w-5 shrink-0 items-center justify-center rounded-md text-[var(--sp-text-muted)] transition-colors hover:bg-[var(--sp-surface-subtle-hover)] hover:text-[var(--sp-text-primary)] cursor-pointer"
                  @pointerdown.stop
                  @click.stop="store.updateCard(card.id, { collapsed: !card.collapsed })"
                >
                  <ChevronDown
                    class="h-3.5 w-3.5 transition-transform duration-150"
                    :class="card.collapsed ? '-rotate-90' : ''"
                  />
                </button>
                <button
                  v-if="cardSubPaths[card.id]"
                  type="button"
                  class="shrink-0 text-[12.5px] font-semibold text-[var(--sp-text-secondary)] hover:text-[var(--sp-text-primary)] cursor-pointer"
                  @pointerdown.stop
                  @click.stop="resetCardRoot(card)"
                >
                  {{ card.title }}
                </button>
                <span
                  v-else
                  class="truncate text-[12.5px] font-semibold text-[var(--sp-text-primary)]"
                >
                  {{ card.title }}
                </span>
                <template v-if="cardSubPaths[card.id]">
                  <span class="shrink-0 text-[11px] text-[var(--sp-text-muted)]">/</span>
                  <span class="truncate text-[12px] font-semibold text-[var(--sp-text-primary)]">
                    {{ cardSubPaths[card.id]?.split(/[/\\]/).pop() }}
                  </span>
                </template>
              </div>

              <button
                v-if="cardSubPaths[card.id]"
                type="button"
                aria-label="返回上级目录"
                class="inline-flex h-5 shrink-0 items-center gap-1 rounded-md bg-[var(--sp-surface-subtle)] px-1.5 text-[10.5px] font-medium text-[var(--sp-accent-text)] transition-colors hover:bg-[var(--sp-accent-soft)] cursor-pointer"
                @pointerdown.stop
                @click.stop="navigateUp(card)"
              >
                <ArrowLeft class="h-3 w-3" />
                <span>返回</span>
              </button>
            </div>

            <!-- 卡片内容（v-show 保活，避免折叠展开时外部插件重新加载） -->
            <div v-show="!card.collapsed" class="mt-2.5">
              <!-- 托管空间 & 文件夹映射真实视图 -->
              <template
                v-if="
                  card.pluginId === 'core.pocket-group' ||
                  card.pluginId === 'core.folder-mirror'
                "
              >
                <!-- 映射目录失效提示 -->
                <div
                  v-if="
                    card.pluginId === 'core.folder-mirror' &&
                    listings[card.id] &&
                    !listings[card.id].exists
                  "
                  class="flex items-center justify-between gap-2 rounded-[var(--sp-radius-control)] bg-[var(--sp-danger-soft)] p-2.5 text-xs"
                >
                  <span class="flex items-center gap-1.5 text-[var(--sp-danger)]">
                    <AlertTriangle class="h-3.5 w-3.5 shrink-0" />
                    <span>映射目录不存在或已移动</span>
                  </span>
                  <SpButton size="sm" variant="secondary" @click="changeMirrorDirectory(card)">
                    重新选择
                  </SpButton>
                </div>

                <!-- 真实文件网格 / 列表（支持内部拖拽排序 + 长文件名悬浮气泡） -->
                <FileEntryList
                  v-else-if="cardVisibleEntries(card).length > 0"
                  :key="`${card.id}|${listings[card.id]?.dirPath || 'root'}|${card.viewMode}`"
                  :card-id="card.id"
                  :entries="cardVisibleEntries(card)"
                  :view-mode="card.viewMode"
                  :get-icon="getIcon"
                  :allow-reorder="searchQuery.trim().length === 0"
                  :allow-drag-out="true"
                  :external-dragging-path="internalFileDrag?.entry.path ?? null"
                  :open-mode="store.state.fileOpenMode"
                  @open="(entry, ev) => handleOpenEntry(card.id, entry, ev)"
                  @contextmenu="(entry, ev) => openFileContextMenu(entry, ev, card.id)"
                  @reorder="(ordered) => saveCardFileOrder(card, ordered)"
                  @dragging-change="(v) => (fileDragging = v)"
                  @file-drag-start="onCardFileDragStart"
                />

                <!-- 空状态引导拖入 -->
                <div
                  v-else
                  class="flex flex-col items-center justify-center rounded-[var(--sp-radius-control)] border border-dashed border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] py-4 text-center"
                >
                  <FolderPlus class="h-4 w-4 text-[var(--sp-text-muted)]" />
                  <p class="mt-1 text-[11px] text-[var(--sp-text-muted)]">
                    {{
                      searchQuery
                        ? '该卡片下无匹配文件'
                        : '将桌面文件、快捷方式或文件夹拖入此处'
                    }}
                  </p>
                </div>
              </template>

              <!-- 真实最近使用卡片（支持网格 / 列表视图切换 + 长文件名悬浮气泡） -->
              <template v-else-if="card.pluginId === 'core.recent'">
                <template v-if="filteredRecentItems.length > 0">
                  <div
                    v-if="card.viewMode === 'grid'"
                    :key="`${card.id}|grid`"
                    class="grid gap-1"
                    style="grid-template-columns: repeat(auto-fill, minmax(56px, 1fr))"
                  >
                    <button
                      v-for="item in filteredRecentItems"
                      :key="item.path"
                      type="button"
                      class="group flex flex-col items-center gap-1 rounded-[var(--sp-radius-control)] px-0.5 py-1.5 text-center transition-colors duration-120 cursor-pointer touch-none"
                      :class="
                        internalFileDrag?.entry.path === item.path
                          ? 'border border-dashed border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] opacity-35'
                          : selectedRecentPath === item.path
                            ? 'bg-[var(--sp-accent-soft)] ring-1 ring-[var(--sp-accent)]/40'
                            : 'hover:bg-[var(--sp-surface-subtle-hover)] active:scale-95'
                      "
                      @mouseenter="onRecentMouseEnter(item, $event)"
                      @mouseleave="hideRecentTooltip"
                      @pointerdown="onRecentPointerDown(card, item, $event)"
                      @click="onRecentItemClick(item, $event)"
                      @dblclick="onRecentItemDblClick(item, $event)"
                      @contextmenu.stop.prevent="openRecentContextMenu(item, $event)"
                    >
                      <div class="flex h-[30px] w-[30px] items-center justify-center">
                        <img
                          v-if="getIcon(item.path)"
                          :src="getIcon(item.path)"
                          alt=""
                          class="h-[30px] w-[30px] object-contain transition-transform duration-150 group-hover:scale-105"
                          draggable="false"
                        />
                        <Folder
                          v-else-if="item.isDir"
                          class="h-6 w-6 text-[var(--sp-accent)]"
                        />
                        <FileText
                          v-else
                          class="h-6 w-6 text-[var(--sp-text-secondary)]"
                        />
                      </div>
                      <span class="line-clamp-2 min-h-[25px] w-full [overflow-wrap:anywhere] text-[10px] leading-[1.24] text-[var(--sp-text-primary)]">
                        {{ item.name }}
                      </span>
                    </button>
                  </div>

                  <div v-else :key="`${card.id}|list`" class="space-y-1">
                    <button
                      v-for="item in filteredRecentItems"
                      :key="item.path"
                      type="button"
                      class="flex w-full items-center justify-between gap-2.5 rounded-[var(--sp-radius-control)] px-2 py-1.5 text-left transition-colors cursor-pointer touch-none"
                      :class="
                        internalFileDrag?.entry.path === item.path
                          ? 'border border-dashed border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] opacity-35'
                          : selectedRecentPath === item.path
                            ? 'bg-[var(--sp-accent-soft)] ring-1 ring-[var(--sp-accent)]/40'
                            : 'hover:bg-[var(--sp-surface-subtle-hover)]'
                      "
                      @mouseenter="onRecentMouseEnter(item, $event)"
                      @mouseleave="hideRecentTooltip"
                      @pointerdown="onRecentPointerDown(card, item, $event)"
                      @click="onRecentItemClick(item, $event)"
                      @dblclick="onRecentItemDblClick(item, $event)"
                      @contextmenu.stop.prevent="openRecentContextMenu(item, $event)"
                    >
                      <div class="flex min-w-0 items-center gap-2">
                        <img
                          v-if="getIcon(item.path)"
                          :src="getIcon(item.path)"
                          alt=""
                          class="h-4 w-4 shrink-0 object-contain"
                          draggable="false"
                        />
                        <Folder
                          v-else-if="item.isDir"
                          class="h-4 w-4 shrink-0 text-[var(--sp-accent)]"
                        />
                        <FileText
                          v-else
                          class="h-4 w-4 shrink-0 text-[var(--sp-text-secondary)]"
                        />
                        <span class="truncate text-xs font-medium text-[var(--sp-text-primary)]">
                          {{ item.name }}
                        </span>
                      </div>
                      <span class="shrink-0 text-[10px] text-[var(--sp-text-muted)]">
                        {{ item.openCount }} 次
                      </span>
                    </button>
                  </div>
                </template>
                <div
                  v-else
                  class="flex items-center gap-2.5 rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] px-2.5 py-2.5 text-xs text-[var(--sp-text-secondary)]"
                >
                  <Clock class="h-4 w-4 shrink-0 text-[var(--sp-text-muted)]" />
                  <span>打开过的应用和文档会自动出现在这里</span>
                </div>
              </template>

              <!-- 外部 JS/CSS 插件卡片（Shadow DOM 隔离 + 异常边界） -->
              <template v-else>
                <ExternalPluginCard
                  :card="card"
                  :theme="store.state.effectiveTheme"
                  :disabled="store.state.disabledPlugins.includes(card.pluginId)"
                  :visible="
                    store.state.drawerOpen &&
                    !card.collapsed &&
                    space.id === activeSpaceId &&
                    cardMatchesSearch(card)
                  "
                  :register-drop-handler="registerPluginDropHandler"
                  :register-action-handler="registerPluginActionHandler"
                  :register-context-menu="registerPluginContextMenu"
                  :register-search-handler="registerPluginSearchHandler"
                  :register-notify-action-handler="registerPluginNotifyActionHandler"
                  :open-popup-menu="openPluginPopupMenu"
                  :open-form-modal="openPluginFormModal"
                  @plugin-drag-start="onPluginDragStart"
                />
              </template>
            </div>
          </section>

          <div
            v-if="cardsForSpace(space.id).filter(cardMatchesSearch).length === 0"
            key="__empty__"
            class="flex flex-col items-center justify-center rounded-[var(--sp-radius-card)] border border-dashed border-[var(--sp-card-border)] py-10 text-center"
          >
            <Sparkles class="h-5 w-5 text-[var(--sp-text-muted)]" />
            <p class="mt-2 text-xs text-[var(--sp-text-secondary)]">
              {{ searchQuery ? '没有匹配的卡片或文件' : '当前空间还没有卡片，进入整理模式即可添加' }}
            </p>
            <SpButton
              v-if="!searchQuery"
              size="sm"
              variant="secondary"
              class="mt-3"
              @click="editMode = true; pickerOpen = true"
            >
              <Plus class="h-3.5 w-3.5" />
              <span>添加卡片</span>
            </SpButton>
          </div>
        </TransitionGroup>
        </div>
      </SpScrollArea>

      <!-- 底部搜索快捷键提示（靠左对齐 + 描边键盘徽章） -->
      <footer class="flex h-8 shrink-0 items-center border-t border-[var(--sp-card-border)] px-3.5 text-[11px] text-[var(--sp-text-muted)]">
        <div class="flex shrink-0 items-center gap-1">
          <span class="mr-0.5 text-[10.5px]">搜索</span>
          <template v-for="(key, idx) in shortcutKeys" :key="key + idx">
            <span v-if="idx > 0" class="text-[10px] opacity-60">+</span>
            <kbd
              class="rounded-[5px] border border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] px-1.5 py-[1px] font-mono text-[10px] font-medium text-[var(--sp-text-secondary)]"
            >
              {{ key }}
            </kbd>
          </template>
        </div>
      </footer>
    </aside>

    <!-- 空间标签拖动跟随浮层 -->
    <Teleport to="body">
      <div
        v-if="internalFileDrag"
        class="sp-popover-surface pointer-events-none fixed left-0 top-0 z-[78] rounded-[var(--sp-radius-control)] border border-[var(--sp-accent)] shadow-2xl"
        :style="{
          width: `${Math.max(internalFileDrag.width, 132)}px`,
          minHeight: `${internalFileDrag.height}px`,
          transform: `translate3d(${internalFileDrag.x}px, ${internalFileDrag.y}px, 0) scale(1.03)`,
        }"
      >
        <div class="flex items-center gap-2 px-2 py-1.5">
          <img
            v-if="internalFileDrag.previewUrl"
            :src="internalFileDrag.previewUrl"
            alt=""
            class="h-7 w-7 shrink-0 rounded object-cover"
            draggable="false"
          />
          <img
            v-else-if="internalFileDrag.entry.path && getIcon(internalFileDrag.entry.path)"
            :src="getIcon(internalFileDrag.entry.path)"
            alt=""
            class="h-6 w-6 shrink-0 object-contain"
            draggable="false"
          />
          <Folder
            v-else-if="internalFileDrag.entry.isDir"
            class="h-5 w-5 shrink-0 text-[var(--sp-accent)]"
          />
          <FileText v-else class="h-5 w-5 shrink-0 text-[var(--sp-text-secondary)]" />
          <div class="min-w-0 flex-1">
            <div class="truncate text-xs font-medium text-[var(--sp-text-primary)]">
              {{ internalFileDrag.entry.name }}
            </div>
            <div class="truncate text-[10px] text-[var(--sp-accent-text)]">
              {{
                internalFileDrag.hoverSpaceId
                  ? '松手或悬停切换空间'
                  : internalFileDrag.targetCardId
                    ? internalFileDrag.defaultCopy || ctrlHeld
                      ? '松手复制到此分组'
                      : '松手移入此分组'
                    : '拖出侧栏可放到外部'
              }}
            </div>
          </div>
        </div>
      </div>
    </Teleport>

    <Teleport to="body">
      <div
        v-if="spaceGhost"
        class="sp-popover-surface pointer-events-none fixed left-0 top-0 z-[72] flex items-center justify-center rounded-[6px] border border-[var(--sp-accent)] px-2.5 text-xs font-medium text-[var(--sp-text-primary)] shadow-lg"
        :style="{
          width: `${spaceGhost.width}px`,
          height: `${spaceGhost.height}px`,
          transform: `translate3d(${spaceGhost.x}px, ${spaceGhost.y}px, 0) scale(1.04)`,
        }"
      >
        {{ spaceGhost.name }}
      </div>
    </Teleport>

    <!-- 卡片拖动跟随浮层（营造抬升手感） -->
    <Teleport to="body">
      <div
        v-if="cardGhost"
        class="sp-popover-surface pointer-events-none fixed left-0 top-0 z-[70] flex flex-col justify-between rounded-[var(--sp-radius-card)] border border-[var(--sp-accent)] p-3 shadow-2xl"
        :style="{
          width: `${cardGhost.width}px`,
          height: `${cardGhost.height}px`,
          transform: `translate3d(${cardGhost.x}px, ${cardGhost.y}px, 0) scale(1.025)`,
        }"
      >
        <div class="flex items-center gap-1.5">
          <ChevronDown class="h-3.5 w-3.5 text-[var(--sp-accent)]" />
          <span class="truncate text-[12.5px] font-semibold text-[var(--sp-text-primary)]">
            {{ cardGhost.title }}
          </span>
        </div>
        <div class="text-[10.5px] text-[var(--sp-accent-text)]" v-if="cardDragHoverSpaceId">
          松手移入「{{
            store.state.workspace.spaces.find((s) => s.id === cardDragHoverSpaceId)?.name ??
            '目标空间'
          }}」
        </div>
        <div v-else class="text-[10.5px] text-[var(--sp-text-muted)]">
          拖动调整顺序，或拖到上方空间标签切换所属空间
        </div>
      </div>
    </Teleport>

    <!-- 最近使用长文件名悬浮气泡 -->
    <Teleport to="body">
      <Transition
        enter-active-class="transition duration-130 ease-out"
        enter-from-class="opacity-0 scale-95"
        enter-to-class="opacity-100 scale-100"
        leave-active-class="transition duration-90 ease-in"
        leave-from-class="opacity-100 scale-100"
        leave-to-class="opacity-0 scale-95"
      >
        <div
          v-if="recentTooltip.visible"
          ref="recentTooltipEl"
          class="sp-popover-surface pointer-events-none fixed z-[85] max-w-[240px] rounded-[9px] px-2.5 py-1.5"
          :style="{
            left: `${recentTooltip.x}px`,
            top: `${recentTooltip.y}px`,
            transform: recentTooltip.below ? 'translateY(0)' : 'translateY(-100%)',
          }"
        >
          <div class="[overflow-wrap:anywhere] text-[11.5px] font-medium leading-snug text-[var(--sp-text-primary)]">
            {{ recentTooltip.name }}
          </div>
          <div class="mt-0.5 break-all text-[10px] text-[var(--sp-text-muted)]">
            {{ recentTooltip.path }}
          </div>
        </div>
      </Transition>
    </Teleport>

    <!-- 卡片右键菜单（含原地二次确认移除） -->
    <SpContextMenu
      :visible="cardMenu.visible"
      :x="cardMenu.x"
      :y="cardMenu.y"
      :items="cardMenuItems"
      @close="cardMenu.visible = false"
      @select="onCardMenuSelect"
    />

    <!-- 文件右键菜单（含原地二次确认移入回收站） -->
    <SpContextMenu
      :visible="fileMenu.visible"
      :x="fileMenu.x"
      :y="fileMenu.y"
      :items="fileMenuItems"
      @close="fileMenu.visible = false"
      @select="onFileMenuSelect"
    />

    <!-- 最近使用右键菜单（含原地二次确认移除） -->
    <SpContextMenu
      :visible="recentMenu.visible"
      :x="recentMenu.x"
      :y="recentMenu.y"
      :items="recentMenuItems"
      @close="recentMenu.visible = false"
      @select="onRecentMenuSelect"
    />

    <!-- 空间标签右键菜单（重命名 + 原地二次确认删除 + 撤回） -->
    <SpContextMenu
      :visible="spaceMenu.visible"
      :x="spaceMenu.x"
      :y="spaceMenu.y"
      :items="spaceMenuItems"
      @close="spaceMenu.visible = false"
      @select="onSpaceMenuSelect"
    />

    <!-- 多屏独立显示桌面选择菜单 -->
    <SpContextMenu
      :visible="desktopMenu.visible"
      :x="desktopMenu.x"
      :y="desktopMenu.y"
      :items="desktopMenuItems"
      @close="desktopMenu.visible = false"
      @select="onDesktopMenuSelect"
    />

    <!-- 扩展插件通用弹出菜单 -->
    <SpContextMenu
      :visible="pluginPopupMenu.visible"
      :x="pluginPopupMenu.x"
      :y="pluginPopupMenu.y"
      :items="pluginPopupMenu.items"
      @close="pluginPopupMenu.visible = false"
      @select="onPluginPopupMenuSelect"
    />

    <!-- 扩展插件通用表单弹窗 -->
    <SpModal
      :visible="pluginFormDialog.visible"
      :title="pluginFormDialog.options?.title ?? ''"
      :description="pluginFormDialog.options?.description"
      width-class="max-w-[380px]"
      @close="cancelPluginForm"
    >
      <div v-if="pluginFormDialog.options" class="space-y-3">
        <div
          v-for="field in pluginFormDialog.options.fields"
          :key="field.key"
          class="space-y-1"
        >
          <label class="block text-[11.5px] font-medium text-[var(--sp-text-secondary)]">
            {{ field.label }}
            <span v-if="field.required" class="text-[var(--sp-danger)]">*</span>
          </label>
          <SpSelect
            v-if="field.type === 'select' && field.options"
            :model-value="pluginFormDialog.values[field.key] ?? ''"
            :options="field.options"
            class="w-full"
            @update:model-value="pluginFormDialog.values[field.key] = String($event); pluginFormDialog.errorMsg = null"
          />
          <textarea
            v-else-if="field.type === 'textarea'"
            v-model="pluginFormDialog.values[field.key]"
            rows="3"
            :placeholder="field.placeholder"
            class="w-full rounded-[var(--sp-radius-control)] border border-[var(--sp-input-border)] bg-[var(--sp-surface-subtle)] px-2.5 py-1.5 text-xs text-[var(--sp-text-primary)] placeholder:text-[var(--sp-text-muted)] outline-none focus:border-[var(--sp-accent)]"
            @input="pluginFormDialog.errorMsg = null"
          />
          <SpInput
            v-else
            :model-value="pluginFormDialog.values[field.key] ?? ''"
            :type="field.type === 'number' ? 'number' : 'text'"
            :placeholder="field.placeholder"
            @update:model-value="pluginFormDialog.values[field.key] = String($event); pluginFormDialog.errorMsg = null"
            @keydown.enter="submitPluginForm"
          />
          <p v-if="field.hint" class="text-[10.5px] text-[var(--sp-text-muted)]">
            {{ field.hint }}
          </p>
        </div>
        <p v-if="pluginFormDialog.errorMsg" class="text-[11px] font-medium text-[var(--sp-danger)]">
          {{ pluginFormDialog.errorMsg }}
        </p>
      </div>
      <template #footer>
        <SpButton variant="ghost" @click="cancelPluginForm">
          {{ pluginFormDialog.options?.cancelLabel ?? '取消' }}
        </SpButton>
        <SpButton variant="primary" @click="submitPluginForm">
          {{ pluginFormDialog.options?.submitLabel ?? '确定' }}
        </SpButton>
      </template>
    </SpModal>

    <!-- 重命名弹窗 -->
    <SpModal
      :visible="renameDialog.visible"
      :title="
        renameDialog.mode === 'card'
          ? '重命名卡片'
          : renameDialog.mode === 'space'
            ? '重命名空间'
            : '重命名文件'
      "
      @close="renameDialog.visible = false"
    >
      <SpInput
        v-model="renameDialog.title"
        placeholder="输入新的名称..."
        @keydown.enter="submitRename"
      />
      <template #footer>
        <SpButton variant="ghost" @click="renameDialog.visible = false">取消</SpButton>
        <SpButton variant="primary" @click="submitRename">保存</SpButton>
      </template>
    </SpModal>

    <!-- 新建空间弹窗 -->
    <SpModal
      :visible="newSpaceDialog.visible"
      title="新建空间标签页"
      @close="newSpaceDialog.visible = false"
    >
      <SpInput
        v-model="newSpaceDialog.name"
        placeholder="输入空间名称，如：娱乐、学习、开发..."
        @keydown.enter="submitNewSpace"
      />
      <template #footer>
        <SpButton variant="ghost" @click="newSpaceDialog.visible = false">取消</SpButton>
        <SpButton variant="primary" @click="submitNewSpace">创建</SpButton>
      </template>
    </SpModal>

    <!-- 新建子文件夹弹窗 -->
    <SpModal
      :visible="newFolderDialog.visible"
      title="新建子文件夹"
      @close="newFolderDialog.visible = false"
    >
      <SpInput
        v-model="newFolderDialog.name"
        placeholder="输入文件夹名称..."
        @keydown.enter="submitNewFolder"
      />
      <template #footer>
        <SpButton variant="ghost" @click="newFolderDialog.visible = false">取消</SpButton>
        <SpButton variant="primary" @click="submitNewFolder">创建</SpButton>
      </template>
    </SpModal>

    <!-- 同名文件冲突处理弹窗 -->
    <SpModal
      :visible="conflictDialog.visible"
      title="目标目录已存在同名文件"
      :description="`发现 ${conflictDialog.conflicts.length} 个同名文件或快捷方式，请选择处理方式：`"
      width-class="max-w-[420px]"
      @close="conflictDialog.visible = false"
    >
      <div class="max-h-28 space-y-1 overflow-y-auto rounded-[var(--sp-radius-control)] bg-[var(--sp-surface-subtle)] p-2.5 text-xs text-[var(--sp-text-secondary)]">
        <div v-for="c in conflictDialog.conflicts" :key="c" class="truncate">
          {{ c.split(/[/\\]/).pop() }}
        </div>
      </div>
      <template #footer>
        <SpButton variant="ghost" @click="resolveConflict('skip')">跳过</SpButton>
        <SpButton variant="secondary" @click="resolveConflict('overwrite')">覆盖</SpButton>
        <SpButton variant="primary" @click="resolveConflict('rename')">保留两者</SpButton>
      </template>
    </SpModal>

    <SpRecoveryModal
      :report="store.state.recovery"
      :busy="recoveryBusy"
      @restore="handleRestoreBackup"
      @dismiss="handleDismissRecovery"
    />

    <SpToastHost bottom-class="bottom-11" />
  </div>
</template>
