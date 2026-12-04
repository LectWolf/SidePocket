const STORAGE_ITEMS = 'items'
const STORAGE_CONFIG = 'config'
const CAPACITIES = [10, 20, 50, 100]
const HEIGHT_MODES = ['compact', 'medium', 'tall']
const MAX_UNDO_STACK = 20

const IMAGE_EXTS = new Set(['png', 'apng', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'svg', 'avif', 'ico'])
const VIDEO_EXTS = new Set(['mp4', 'm4v', 'webm', 'mov', 'mkv', 'avi', 'ogv'])
const AUDIO_EXTS = new Set(['mp3', 'wav', 'ogg', 'opus', 'flac', 'm4a', 'aac'])

function escapeHtml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

function formatSize(bytes) {
  const n = Number(bytes || 0)
  if (!n) return ''
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`
  return `${(n / (1024 * 1024)).toFixed(1)} MB`
}

function formatTime(ms) {
  const d = new Date(ms || Date.now())
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

function extOf(name) {
  const m = String(name || '').match(/\.([^.]+)$/)
  return m ? m[1].toLowerCase() : ''
}

function extBadge(name) {
  const ext = extOf(name)
  return ext ? ext.slice(0, 4).toUpperCase() : 'FILE'
}

function detectAnimatedBytes(u8) {
  if (!u8 || u8.length < 12) return false
  // WebP: RIFF....WEBP + ANIM / VP8X animation bit
  if (
    u8[0] === 0x52 && u8[1] === 0x49 && u8[2] === 0x46 && u8[3] === 0x46 &&
    u8[8] === 0x57 && u8[9] === 0x45 && u8[10] === 0x42 && u8[11] === 0x50
  ) {
    let off = 12
    while (off + 8 <= u8.length) {
      const id = String.fromCharCode(u8[off], u8[off + 1], u8[off + 2], u8[off + 3])
      const size =
        u8[off + 4] | (u8[off + 5] << 8) | (u8[off + 6] << 16) | ((u8[off + 7] << 24) >>> 0)
      if (id === 'ANIM') return true
      if (id === 'VP8X' && off + 8 < u8.length && (u8[off + 8] & 0x02) !== 0) return true
      const next = off + 8 + size + (size & 1)
      if (next <= off + 8) break
      off = next
    }
    return false
  }
  // PNG / APNG: acTL chunk before IDAT
  if (
    u8[0] === 0x89 && u8[1] === 0x50 && u8[2] === 0x4e && u8[3] === 0x47 &&
    u8[4] === 0x0d && u8[5] === 0x0a && u8[6] === 0x1a && u8[7] === 0x0a
  ) {
    let off = 8
    while (off + 12 <= u8.length) {
      const len =
        ((u8[off] << 24) >>> 0) | (u8[off + 1] << 16) | (u8[off + 2] << 8) | u8[off + 3]
      const type = String.fromCharCode(u8[off + 4], u8[off + 5], u8[off + 6], u8[off + 7])
      if (type === 'acTL') return true
      if (type === 'IDAT' || type === 'IEND') return false
      off = off + 12 + len
    }
    return false
  }
  // GIF87a / GIF89a: >= 2 image descriptors (0x2C)
  if (u8[0] === 0x47 && u8[1] === 0x49 && u8[2] === 0x46 && u8[3] === 0x38) {
    const packed = u8[10]
    let pos = 13 + ((packed & 0x80) !== 0 ? 3 * (1 << ((packed & 0x07) + 1)) : 0)
    let frames = 0
    while (pos < u8.length) {
      const blk = u8[pos]
      if (blk === 0x3b) break
      if (blk === 0x21) {
        pos += 2
        while (pos < u8.length) {
          const sl = u8[pos++]
          if (sl === 0) break
          pos += sl
        }
      } else if (blk === 0x2c) {
        frames += 1
        if (frames >= 2) return true
        if (pos + 10 > u8.length) break
        const lp = u8[pos + 9]
        pos += 10 + ((lp & 0x80) !== 0 ? 3 * (1 << ((lp & 0x07) + 1)) : 0)
        if (pos >= u8.length) break
        pos += 1
        while (pos < u8.length) {
          const sl = u8[pos++]
          if (sl === 0) break
          pos += sl
        }
      } else {
        break
      }
    }
    return false
  }
  return false
}

function itemKindLabel(item) {
  if (!item) return '文件'
  if (item.kind === 'image') return item.animated ? '动图' : '图片'
  if (item.kind === 'video') return '视频'
  if (item.kind === 'audio') return '音频'
  if (item.kind === 'text') return item.html ? '富文本' : '文本'
  return '文件'
}

function inferMediaKindFromName(name) {
  const ext = extOf(name)
  if (IMAGE_EXTS.has(ext)) return 'image'
  if (VIDEO_EXTS.has(ext)) return 'video'
  if (AUDIO_EXTS.has(ext)) return 'audio'
  return 'file'
}

function inferMimeFromName(name) {
  switch (extOf(name)) {
    case 'png':
      return 'image/png'
    case 'apng':
      return 'image/apng'
    case 'gif':
      return 'image/gif'
    case 'webp':
      return 'image/webp'
    case 'jpg':
    case 'jpeg':
      return 'image/jpeg'
    case 'bmp':
      return 'image/bmp'
    case 'svg':
      return 'image/svg+xml'
    case 'avif':
      return 'image/avif'
    case 'mp4':
    case 'm4v':
      return 'video/mp4'
    case 'webm':
      return 'video/webm'
    case 'mov':
      return 'video/quicktime'
    case 'mkv':
      return 'video/x-matroska'
    case 'avi':
      return 'video/x-msvideo'
    case 'ogv':
      return 'video/ogg'
    case 'mp3':
      return 'audio/mpeg'
    case 'wav':
      return 'audio/wav'
    case 'ogg':
    case 'opus':
      return 'audio/ogg'
    case 'flac':
      return 'audio/flac'
    case 'm4a':
    case 'aac':
      return 'audio/mp4'
    default:
      return 'application/octet-stream'
  }
}

async function imageUrlToPngArrayBuffer(srcUrl) {
  const img = new Image()
  img.crossOrigin = 'anonymous'
  await new Promise((resolve, reject) => {
    img.onload = resolve
    img.onerror = () => reject(new Error('图片解码失败'))
    img.src = srcUrl
  })
  const canvas = document.createElement('canvas')
  canvas.width = img.naturalWidth || img.width || 1
  canvas.height = img.naturalHeight || img.height || 1
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('画布上下文不可用')
  ctx.drawImage(img, 0, 0)
  const blob = await new Promise((resolve, reject) => {
    canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('生成 PNG 失败'))), 'image/png')
  })
  return blob.arrayBuffer()
}

function parseCfHtml(rawHtml) {
  const s = String(rawHtml || '').trim()
  if (!s) return { fragment: '', sourceUrl: null }
  let sourceUrl = null
  const srcMatch = s.match(/^SourceURL:\s*(https?:\/\/\S+)/im)
  if (srcMatch && srcMatch[1]) {
    sourceUrl = srcMatch[1].trim()
  }
  const startMarker = '<!--StartFragment-->'
  const endMarker = '<!--EndFragment-->'
  const idx = s.indexOf(startMarker)
  if (idx >= 0) {
    const after = s.slice(idx + startMarker.length)
    const endIdx = after.indexOf(endMarker)
    return {
      fragment: (endIdx >= 0 ? after.slice(0, endIdx) : after).trim(),
      sourceUrl,
    }
  }
  const lines = s.split(/\r?\n/)
  let bodyStart = 0
  while (
    bodyStart < lines.length &&
    /^(Version|StartHTML|EndHTML|StartFragment|EndFragment|StartSelection|EndSelection|SourceURL):/i.test(
      lines[bodyStart].trim(),
    )
  ) {
    bodyStart += 1
  }
  return {
    fragment: (bodyStart > 0 ? lines.slice(bodyStart).join('\n') : s).trim(),
    sourceUrl,
  }
}

function sanitizeRichHtml(rawHtml) {
  const { fragment: frag } = parseCfHtml(rawHtml)
  if (!frag) return ''
  try {
    const parser = new DOMParser()
    const doc = parser.parseFromString(frag, 'text/html')
    doc
      .querySelectorAll('script, style, iframe, object, embed, link, meta, base')
      .forEach((el) => el.remove())

    const allowedStyleProps = new Set([
      'font-weight',
      'font-style',
      'text-decoration',
      'text-decoration-line',
      'text-align',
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
            .map((part) => part.trim())
            .filter((part) => {
              const colon = part.indexOf(':')
              if (colon <= 0) return false
              const prop = part.slice(0, colon).trim().toLowerCase()
              const val = part.slice(colon + 1).trim()
              if (prop === 'font-size') {
                return /^([\d.]+(px|em|rem|%))$/i.test(val)
              }
              return allowedStyleProps.has(prop)
            })
            .map((part) => {
              const colon = part.indexOf(':')
              const prop = part.slice(0, colon).trim().toLowerCase()
              const val = part.slice(colon + 1).trim()
              if (prop === 'font-size') {
                const px = val.match(/^([\d.]+)px$/i)
                if (px) {
                  return `font-size: ${Math.min(22, Math.max(10, Number(px[1])))}px`
                }
              }
              return part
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
    return escapeHtml(frag)
  }
}

export default {
  async mount(container, sdk) {
    let items = []
    let config = { maxItems: 20, heightMode: 'medium' }
    let undoStack = []
    let contextMenu = null // { itemId, x, y }
    let previewState = null // { itemId, x, y }
    let previewTimer = null
    let hidePreviewTimer = null
    let previewCleanup = null
    let disposed = false

    const resolvedPaths = new Map() // fileName -> absolute disk path
    const failedMedia = new Set() // fileName -> load failed flag

    let pendingDrag = null // { item, downX, downY, rect }
    let dragTriggered = false
    let unlistenDrop = null
    let unlistenConfig = null
    let unlistenAction = null
    let unlistenSearchExec = null

    function normalizeConfig(raw) {
      if (!raw || typeof raw !== 'object') return null
      const cap = Number(raw.maxItems)
      const hm = String(raw.heightMode || '')
      return {
        maxItems: CAPACITIES.includes(cap) ? cap : 20,
        heightMode: HEIGHT_MODES.includes(hm) ? hm : 'medium',
      }
    }

    function normalizeStoredItem(it) {
      if (!it || typeof it !== 'object') return it
      if (it.kind === 'text' || !it.fileName) return it
      const inferredKind = inferMediaKindFromName(it.fileName)
      const inferredMime = inferMimeFromName(it.fileName)
      return {
        ...it,
        kind: inferredKind,
        mime: it.mime && it.mime !== 'application/octet-stream' ? it.mime : inferredMime,
      }
    }

    const [savedItems, savedLegacyCfg] = await Promise.all([
      sdk.storage.get(STORAGE_ITEMS),
      sdk.storage.get(STORAGE_CONFIG),
    ])
    if (Array.isArray(savedItems)) {
      items = savedItems.map(normalizeStoredItem)
    }
    const cardCfgRaw = sdk.getConfig()
    const parsedCardCfg = normalizeConfig(cardCfgRaw)
    const parsedLegacyCfg = normalizeConfig(savedLegacyCfg)
    if (cardCfgRaw && (cardCfgRaw.maxItems !== undefined || cardCfgRaw.heightMode !== undefined)) {
      config = parsedCardCfg || config
    } else if (parsedLegacyCfg) {
      config = parsedLegacyCfg
      void sdk.updateConfig(config)
    }
    if (disposed) return

    function syncCardMenu() {
      const heightLabels = [
        ['compact', '紧凑窗口'],
        ['medium', '标准窗口'],
        ['tall', '加高窗口'],
      ]
      sdk.contextMenu?.setItems([
        { id: 'stash:paste', label: '粘贴剪贴板内容', icon: 'paste' },
        { id: 'div-stash-cap', label: '', divider: true },
        { id: 'hdr-stash-cap', label: '最多保留条数', header: true },
        ...CAPACITIES.map((cap) => ({
          id: `stash-cap:${cap}`,
          label: `保留 ${cap} 条`,
          checked: config.maxItems === cap,
        })),
        { id: 'div-stash-h', label: '', divider: true },
        { id: 'hdr-stash-h', label: '滚动窗口高度', header: true },
        ...heightLabels.map(([hid, hlabel]) => ({
          id: `stash-height:${hid}`,
          label: hlabel,
          checked: config.heightMode === hid,
        })),
        { id: 'div-stash-clear', label: '', divider: true },
        {
          id: 'stash:clear-unpinned',
          label: '清空未置顶条目',
          confirmLabel: '再次点击确认清空',
          icon: 'trash',
          danger: true,
        },
      ])
    }

    function buildSearchItems() {
      return items.map((item) => {
        const typeLabel = `暂存 · ${itemKindLabel(item)}`
        const iconKey =
          item.kind === 'image'
            ? 'image'
            : item.kind === 'video'
              ? 'video'
              : item.kind === 'audio'
                ? 'music'
                : item.kind === 'text'
                  ? 'text'
                  : 'file'
        const snippet =
          item.kind === 'text'
            ? String(item.text || '')
                .replace(/\s+/g, ' ')
                .trim()
                .slice(0, 120)
            : `${formatSize(item.sizeBytes) || '已暂存'} · 点击复制`
        const kws = [item.title]
        if (item.fileName) kws.push(item.fileName)
        if (item.text) kws.push(String(item.text).slice(0, 400))
        return {
          id: item.id,
          title: item.title || '未命名条目',
          subtitle: snippet,
          tag: typeLabel,
          keywords: kws.filter(Boolean),
          icon: iconKey,
          iconUrl:
            item.kind === 'image' && item.fileName && !failedMedia.has(item.fileName)
              ? sdk.vault.mediaUrl(item.fileName)
              : undefined,
        }
      })
    }

    function syncSearchIndex() {
      if (disposed || !sdk.search?.setItems) return
      void sdk.search.setItems(buildSearchItems()).catch(() => {})
    }

    async function persistItems() {
      await sdk.storage.set(STORAGE_ITEMS, items)
      syncSearchIndex()
    }

    async function purgeVaultFiles(list) {
      for (const it of list) {
        if (it.fileName) {
          resolvedPaths.delete(it.fileName)
          failedMedia.delete(it.fileName)
          try {
            await sdk.vault.delete(it.fileName)
          } catch {
            // ignore delete errors
          }
        }
      }
    }

    function pushUndoSnapshot(snapshotItems, label) {
      if (!snapshotItems || snapshotItems.length === 0) return
      undoStack.push({
        items: snapshotItems.map((i) => ({ ...i })),
        label,
      })
      if (undoStack.length > MAX_UNDO_STACK) {
        const dropped = undoStack.shift()
        if (dropped?.items?.length) {
          const activeFiles = new Set(items.map((x) => x.fileName).filter(Boolean))
          const stackFiles = new Set(
            undoStack.flatMap((u) => u.items.map((x) => x.fileName)).filter(Boolean),
          )
          const orphans = dropped.items.filter(
            (x) => x.fileName && !activeFiles.has(x.fileName) && !stackFiles.has(x.fileName),
          )
          void purgeVaultFiles(orphans)
        }
      }
    }

    async function enforceCapacity() {
      if (items.length <= config.maxItems) return 0
      const keep = []
      const evicted = []
      const pinned = items.filter((i) => i.pinned)
      const normal = items.filter((i) => !i.pinned)
      const normalLimit = Math.max(0, config.maxItems - pinned.length)
      keep.push(...pinned, ...normal.slice(0, normalLimit))
      evicted.push(...normal.slice(normalLimit))
      if (keep.length > config.maxItems) {
        evicted.push(...keep.slice(config.maxItems))
        items = keep.slice(0, config.maxItems)
      } else {
        const keepIds = new Set(keep.map((k) => k.id))
        items = items.filter((i) => keepIds.has(i.id))
      }
      if (evicted.length > 0) {
        pushUndoSnapshot(evicted, `已淘汰 ${evicted.length} 条超限内容`)
      }
      return evicted.length
    }

    async function resolveItemPath(item) {
      if (!item.fileName) return null
      const cached = resolvedPaths.get(item.fileName)
      if (cached) return cached
      try {
        const full = await sdk.vault.resolvePath(item.fileName)
        if (!disposed && full) {
          resolvedPaths.set(item.fileName, full)
          return full
        }
      } catch {
        // ignore missing file
      }
      return null
    }

    function hydrateAllPaths() {
      for (const it of items) {
        if (it.fileName && !resolvedPaths.has(it.fileName)) {
          void resolveItemPath(it)
        }
      }
    }

    async function addItemAndSave(newItem) {
      const pinned = items.filter((i) => i.pinned)
      const normal = items.filter((i) => !i.pinned)
      items = [...pinned, newItem, ...normal]
      await enforceCapacity()
      await persistItems()
      void resolveItemPath(newItem)
      render()
    }

    async function createVaultMediaItem(info, fallbackTitle) {
      const nameOnly = fallbackTitle || info.fileName
      const kind = info.mediaKind || (info.isImage ? 'image' : inferMediaKindFromName(info.fileName))
      if (info.path) {
        resolvedPaths.set(info.fileName, info.path)
      }
      await addItemAndSave({
        id: `st-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        kind,
        title: nameOnly,
        fileName: info.fileName,
        mime: info.mime || inferMimeFromName(info.fileName),
        animated: Boolean(info.isAnimated),
        sizeBytes: info.sizeBytes,
        pinned: false,
        createdAt: Date.now(),
      })
    }

    function hideHoverPreview() {
      clearTimeout(previewTimer)
      clearTimeout(hidePreviewTimer)
      if (previewState) {
        previewState = null
        renderPreviewEl()
      }
    }

    function scheduleHideHoverPreview() {
      clearTimeout(previewTimer)
      clearTimeout(hidePreviewTimer)
      hidePreviewTimer = setTimeout(() => {
        if (previewState) {
          previewState = null
          renderPreviewEl()
        }
      }, 140)
    }

    function onWindowWheel(e) {
      if (!previewState) return
      const richEl = container.querySelector('.sp-stash-preview-rich')
      if (!richEl) return
      if (richEl.scrollHeight > richEl.clientHeight + 2) {
        e.preventDefault()
        e.stopPropagation()
        richEl.scrollTop += e.deltaY
      }
    }

    async function undoLastDelete() {
      const snap = undoStack.pop()
      if (!snap || !snap.items.length) return
      const existingIds = new Set(items.map((i) => i.id))
      const toRestore = snap.items.filter((i) => !existingIds.has(i.id))
      items = [...toRestore, ...items]
      items.sort((a, b) => Number(Boolean(b.pinned)) - Number(Boolean(a.pinned)))
      await persistItems()
      hydrateAllPaths()
      render()
      sdk.toast.show('已撤回删除', 'success')
    }

    async function deleteItemsWithUndo(targetIds, toastTitle) {
      const idSet = new Set(targetIds)
      const removed = items.filter((i) => idSet.has(i.id))
      if (removed.length === 0) return
      items = items.filter((i) => !idSet.has(i.id))
      pushUndoSnapshot(removed, toastTitle)
      await persistItems()
      render()
      sdk.toast.show(toastTitle, 'danger', 6000, {
        label: '撤回',
        onClick: () => {
          void undoLastDelete()
        },
      })
    }

    async function copyItem(item, plainOnly = false, notifyFromLauncher = false) {
      try {
        if (item.kind === 'text') {
          const htmlToCopy = !plainOnly && item.html ? item.html : undefined
          await sdk.clipboard.copyText(item.text || '', htmlToCopy)
          const label = htmlToCopy ? '已复制文本（含格式）' : '已复制文本'
          if (notifyFromLauncher && sdk.notify?.send) {
            void sdk.notify.send({
              title: label,
              subtitle: '随手暂存篮 · 快捷搜索',
              body: String(item.text || item.title).slice(0, 160),
              tone: 'success',
              badges: [{ label: htmlToCopy ? '富文本' : '纯文本' }],
              durationMs: 3600,
              sound: 'chime',
            })
          } else {
            sdk.toast.show(label, 'success')
          }
          return
        }

        const fullPath = await resolveItemPath(item)
        if (!fullPath) {
          if (notifyFromLauncher && sdk.notify?.send) {
            void sdk.notify.send({
              title: '复制失败：文件已被移动或删除',
              subtitle: '随手暂存篮',
              body: item.title,
              tone: 'danger',
              durationMs: 4000,
            })
          } else {
            sdk.toast.show('文件不存在或已被移除', 'danger')
          }
          return
        }

        if (item.kind === 'image') {
          if (item.mime === 'image/png' || item.mime === 'image/apng') {
            await sdk.clipboard.copyImageFile(fullPath)
          } else {
            try {
              const mediaUrl = sdk.vault.mediaUrl(item.fileName)
              const pngBuf = await imageUrlToPngArrayBuffer(mediaUrl)
              await sdk.clipboard.copyImageBytes(pngBuf, fullPath)
            } catch {
              await sdk.clipboard.copyFiles([fullPath])
            }
          }
          if (notifyFromLauncher && sdk.notify?.send) {
            void sdk.notify.send({
              title: item.animated ? '已复制动图到剪贴板' : '已复制图片到剪贴板',
              subtitle: '随手暂存篮 · 快捷搜索',
              body: item.title,
              iconUrl: sdk.vault.mediaUrl(item.fileName),
              tone: 'success',
              badges: [{ label: itemKindLabel(item) }],
              durationMs: 3600,
              sound: 'chime',
            })
          } else {
            sdk.toast.show('已复制图片到剪贴板', 'success')
          }
          return
        }

        await sdk.clipboard.copyFiles([fullPath])
        if (notifyFromLauncher && sdk.notify?.send) {
          void sdk.notify.send({
            title: `已复制文件「${item.title}」`,
            subtitle: '随手暂存篮 · 快捷搜索',
            body: formatSize(item.sizeBytes) ? `文件大小：${formatSize(item.sizeBytes)}` : '文件已写入剪贴板',
            tone: 'success',
            badges: [{ label: itemKindLabel(item) }],
            durationMs: 3600,
            sound: 'chime',
          })
        } else {
          sdk.toast.show(`已复制文件「${item.title}」`, 'success')
        }
      } catch (err) {
        if (notifyFromLauncher && sdk.notify?.send) {
          void sdk.notify.send({
            title: '复制暂存条目失败',
            subtitle: '随手暂存篮',
            body: String(err),
            tone: 'danger',
            durationMs: 4200,
          })
        } else {
          sdk.toast.show(`复制失败: ${String(err)}`, 'danger')
        }
      }
    }

    async function ingestExternalPayload(payload) {
      try {
        if (Array.isArray(payload.paths) && payload.paths.length > 0) {
          let count = 0
          for (const p of payload.paths) {
            const info = await sdk.vault.importFile(p)
            const nameOnly = p.split(/[/\\]/).pop() || info.fileName
            await createVaultMediaItem(info, nameOnly)
            count += 1
          }
          if (count > 0) {
            sdk.toast.show(`已暂存 ${count} 项`, 'success')
          }
          return
        }

        if (payload.stagedImagePath) {
          const info = await sdk.vault.importFile(payload.stagedImagePath)
          await createVaultMediaItem(info, `图片 ${formatTime(Date.now())}`)
          sdk.toast.show('已暂存图片', 'success')
          return
        }

        if (payload.imageSrc) {
          try {
            const info = await sdk.vault.fetchImageUrl(payload.imageSrc, payload.url || undefined)
            const rawName = payload.imageSrc.split('?')[0].split('/').pop() || info.fileName
            await createVaultMediaItem(
              info,
              rawName.slice(0, 48) || `图片 ${formatTime(Date.now())}`,
            )
            sdk.toast.show('已暂存图片', 'success')
            return
          } catch (fetchErr) {
            const fallbackText = payload.imageSrc || payload.url || ''
            if (fallbackText) {
              await addItemAndSave({
                id: `st-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
                kind: 'text',
                title: fallbackText.slice(0, 48),
                text: fallbackText,
                pinned: false,
                createdAt: Date.now(),
              })
              sdk.toast.show('图片下载受限，已暂存链接', 'warning')
              return
            }
            throw fetchErr
          }
        }

        const rawText = (payload.text || payload.url || '').trim()
        if (rawText) {
          const firstLine = rawText.split(/\r?\n/).find((l) => l.trim()) || rawText
          const rawHtml =
            payload.html && String(payload.html).trim().length > 0 ? String(payload.html) : undefined
          await addItemAndSave({
            id: `st-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            kind: 'text',
            title: firstLine.trim().slice(0, 48),
            text: rawText,
            html: rawHtml,
            pinned: false,
            createdAt: Date.now(),
          })
          sdk.toast.show(rawHtml ? '已暂存富文本' : '已暂存文本', 'success')
        }
      } catch (err) {
        sdk.toast.show(`暂存失败: ${String(err)}`, 'danger')
      }
    }

    async function pasteFromClipboard() {
      try {
        const res = await sdk.vault.importClipboard()
        if (!res || res.kind === 'empty') {
          sdk.toast.show('剪贴板里暂无可存入的内容', 'warning')
          return
        }
        if (res.kind === 'files' && Array.isArray(res.files) && res.files.length > 0) {
          for (const info of res.files) {
            const stripped = info.fileName.replace(/^\d+-/, '') || info.fileName
            await createVaultMediaItem(info, stripped)
          }
          sdk.toast.show(`已暂存 ${res.files.length} 项文件`, 'success')
          return
        }
        if (res.kind === 'image' && Array.isArray(res.files) && res.files.length > 0) {
          await createVaultMediaItem(res.files[0], `截图 ${formatTime(Date.now())}`)
          sdk.toast.show('已暂存剪贴板图片', 'success')
          return
        }
        if (res.kind === 'text' && res.text) {
          await ingestExternalPayload({
            type: 'drop',
            kind: 'text',
            paths: [],
            text: res.text,
            html: res.html,
          })
        }
      } catch (err) {
        sdk.toast.show(`读取剪贴板失败: ${String(err)}`, 'danger')
      }
    }

    async function startItemDrag(item, clientX, clientY, rect) {
      hideHoverPreview()
      const offsetX = Math.max(10, Math.min(rect.width - 10, clientX - rect.left))
      const offsetY = Math.max(8, Math.min(rect.height - 8, clientY - rect.top))
      if (item.kind === 'text') {
        sdk.drag.start({
          dragKind: 'text',
          title: item.title,
          textContent: item.text || '',
          htmlContent: item.html || undefined,
          clientX,
          clientY,
          offsetX,
          offsetY,
          width: Math.max(rect.width, 132),
          height: 44,
        })
        return
      }
      const fullPath = await resolveItemPath(item)
      if (!fullPath) {
        sdk.toast.show('无法定位暂存文件', 'danger')
        return
      }
      sdk.drag.start({
        dragKind: 'file',
        title: item.title,
        filePath: fullPath,
        isDir: false,
        previewUrl: item.kind === 'image' ? sdk.vault.mediaUrl(item.fileName) : undefined,
        clientX,
        clientY,
        offsetX,
        offsetY,
        width: Math.max(rect.width, 132),
        height: 44,
      })
    }

    function onDocPointerMove(e) {
      if (!pendingDrag || dragTriggered) return
      const dist = Math.hypot(e.clientX - pendingDrag.downX, e.clientY - pendingDrag.downY)
      if (dist > 6) {
        dragTriggered = true
        const current = pendingDrag
        pendingDrag = null
        void startItemDrag(current.item, e.clientX, e.clientY, current.rect)
      }
    }

    function onDocPointerUp(e) {
      const current = pendingDrag
      const wasDragged = dragTriggered
      pendingDrag = null
      dragTriggered = false
      if (current && !wasDragged && e.button === 0) {
        void copyItem(current.item)
      }
    }

    function onDocPointerDownOutside() {
      hideHoverPreview()
      if (contextMenu) {
        contextMenu = null
        render()
      }
    }

    function onDocKeyDown(e) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && undoStack.length > 0) {
        const tag = (e.target && e.target.tagName) || ''
        if (tag !== 'INPUT' && tag !== 'TEXTAREA') {
          e.preventDefault()
          void undoLastDelete()
        }
      } else if (e.key === 'Escape' && contextMenu) {
        contextMenu = null
        render()
      }
    }

    async function openEnlargedPreview(item) {
      if (!item || !sdk.ui?.openPreview) return
      if (!['image', 'video', 'audio', 'text'].includes(item.kind)) return
      hideHoverPreview()
      if (contextMenu) {
        contextMenu = null
        render()
      }
      const mediaUrl = item.fileName ? sdk.vault.mediaUrl(item.fileName) : undefined
      const filePath = item.fileName ? await resolveItemPath(item) : undefined
      const sizeText = formatSize(item.sizeBytes)
      const subtitle =
        item.kind === 'text'
          ? `${itemKindLabel(item)} · ${(item.text || '').length} 字`
          : `${itemKindLabel(item)}${sizeText ? ` · ${sizeText}` : ''}`
      await sdk.ui.openPreview({
        kind: item.kind,
        title: item.title || itemKindLabel(item),
        subtitle,
        mediaUrl: mediaUrl || null,
        text: item.text ?? null,
        html: item.html ?? null,
        filePath: filePath || null,
        mime: item.mime || null,
      })
    }

    async function hydrateAnimatedFlags() {
      let updated = false
      for (const it of items) {
        if (it.kind !== 'image' || typeof it.animated === 'boolean' || !it.fileName) continue
        const ext = extOf(it.fileName)
        if (ext !== 'gif' && ext !== 'webp' && ext !== 'png' && ext !== 'apng') {
          it.animated = false
          updated = true
          continue
        }
        try {
          const resp = await fetch(sdk.vault.mediaUrl(it.fileName), {
            headers: { Range: 'bytes=0-65535' },
          })
          if (resp.ok || resp.status === 206) {
            const buf = new Uint8Array(await resp.arrayBuffer())
            it.animated = detectAnimatedBytes(buf)
          } else {
            it.animated = false
          }
          updated = true
        } catch {
          // ignore read error for missing files
        }
      }
      if (!disposed && updated) {
        await persistItems()
        render()
      }
    }

    function formatDurationClock(sec) {
      if (!Number.isFinite(sec) || sec < 0) return '0:00'
      const total = Math.floor(sec)
      const m = Math.floor(total / 60)
      const s = total % 60
      return `${m}:${String(s).padStart(2, '0')}`
    }

    function renderPreviewEl() {
      previewCleanup?.()
      previewCleanup = null
      const prevEl = container.querySelector('.sp-stash-preview')
      if (prevEl) prevEl.remove()
      if (!previewState) return
      const item = items.find((i) => i.id === previewState.itemId)
      if (!item) return

      const mediaUrl = item.fileName ? sdk.vault.mediaUrl(item.fileName) : ''
      const playSvg =
        '<svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor"><path d="M4 2.75a.75.75 0 0 1 1.14-.64l8.5 5.25a.75.75 0 0 1 0 1.28l-8.5 5.25A.75.75 0 0 1 4 13.25V2.75z"/></svg>'
      const pauseSvg =
        '<svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor"><rect x="3.5" y="2.5" width="3.2" height="11" rx="1"/><rect x="9.3" y="2.5" width="3.2" height="11" rx="1"/></svg>'
      const volOnSvg =
        '<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><polygon points="2.5,6 5.5,6 9,3 9,13 5.5,10 2.5,10" fill="currentColor" stroke="none"/><path d="M11.3 5.3a3.8 3.8 0 0 1 0 5.4"/><path d="M13.2 3.6a6.2 6.2 0 0 1 0 8.8"/></svg>'
      const volOffSvg =
        '<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><polygon points="2.5,6 5.5,6 9,3 9,13 5.5,10 2.5,10" fill="currentColor" stroke="none"/><line x1="11.5" y1="5.8" x2="14.5" y2="10.2"/><line x1="14.5" y1="5.8" x2="11.5" y2="10.2"/></svg>'
      const expandSvg =
        '<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="10,2.5 13.5,2.5 13.5,6"/><polyline points="6,13.5 2.5,13.5 2.5,10"/><line x1="13.5" y1="2.5" x2="9.3" y2="6.7"/><line x1="2.5" y1="13.5" x2="6.7" y2="9.3"/></svg>'

      const buildMediaControlsBar = (initialMuted) => `
        <div class="sp-stash-media-bar" data-media-bar>
          <button type="button" class="sp-stash-media-btn" data-media-toggle aria-label="播放或暂停">${playSvg}</button>
          <div class="sp-stash-media-track" data-media-seek>
            <div class="sp-stash-media-fill" data-media-fill style="width:0%"></div>
          </div>
          <span class="sp-stash-media-time" data-media-time>0:00 / 0:00</span>
          <button type="button" class="sp-stash-media-btn" data-media-mute aria-label="静音或取消静音">${initialMuted ? volOffSvg : volOnSvg}</button>
          <div class="sp-stash-vol-track" data-vol-seek title="音量">
            <div class="sp-stash-vol-fill" data-vol-fill style="width:${initialMuted ? '0%' : '80%'}"></div>
          </div>
          <button type="button" class="sp-stash-media-btn" data-media-expand title="放大/全屏查看" aria-label="放大查看">${expandSvg}</button>
        </div>`

      let textSourceUrl = null
      let bodyHtml = ''
      let hasCustomPlayer = false
      if (item.kind === 'image') {
        bodyHtml =
          mediaUrl && !failedMedia.has(item.fileName)
            ? `<img class="sp-stash-preview-img" src="${escapeHtml(mediaUrl)}" alt="" />`
            : `<div class="sp-stash-preview-rich">图片文件不存在或无法预览</div>`
      } else if (item.kind === 'video') {
        if (mediaUrl && !failedMedia.has(item.fileName)) {
          hasCustomPlayer = true
          bodyHtml = `<div class="sp-stash-media-wrap">
            <video class="sp-stash-preview-video" src="${escapeHtml(mediaUrl)}" autoplay muted loop playsinline></video>
            ${buildMediaControlsBar(true)}
          </div>`
        } else {
          bodyHtml = `<div class="sp-stash-preview-rich">视频文件不存在或无法播放</div>`
        }
      } else if (item.kind === 'audio') {
        if (mediaUrl && !failedMedia.has(item.fileName)) {
          hasCustomPlayer = true
          bodyHtml = `<div class="sp-stash-media-wrap is-audio">
            <audio class="sp-stash-preview-audio-el" src="${escapeHtml(mediaUrl)}" preload="metadata"></audio>
            <div class="sp-stash-audio-head">
              <span class="sp-stash-audio-badge">音频</span>
              <span class="sp-stash-audio-name">${escapeHtml(item.title)}</span>
            </div>
            ${buildMediaControlsBar(false)}
          </div>`
        } else {
          bodyHtml = `<div class="sp-stash-preview-rich">音频文件不存在或无法播放</div>`
        }
      } else if (item.kind === 'text') {
        const parsed = item.html ? parseCfHtml(item.html) : { fragment: '', sourceUrl: null }
        textSourceUrl = parsed.sourceUrl
        const inner = parsed.fragment
          ? sanitizeRichHtml(item.html)
          : escapeHtml(item.text || '').replace(/\r?\n/g, '<br>')
        let hostBadge = ''
        if (textSourceUrl) {
          let label = textSourceUrl
          try {
            label = new URL(textSourceUrl).host
          } catch {
            // keep raw
          }
          hostBadge = `<button type="button" class="sp-stash-source-pill" data-preview-source title="${escapeHtml(textSourceUrl)}">来源：${escapeHtml(label)}</button>`
        }
        bodyHtml = `${hostBadge}<div class="sp-stash-preview-rich">${inner}</div>`
      } else {
        bodyHtml = `<div class="sp-stash-preview-rich">${escapeHtml(item.title)}</div>`
      }

      const rightMeta =
        item.kind === 'text'
          ? `${(item.text || '').length} 字${item.html ? ' · 含格式' : ''}`
          : `${formatSize(item.sizeBytes)}${item.sizeBytes ? ' · ' : ''}${formatTime(item.createdAt)}`
      const canExpand = ['image', 'video', 'audio', 'text'].includes(item.kind)

      const box = document.createElement('div')
      box.className = 'sp-stash-preview'
      box.style.left = `${previewState.x}px`
      box.style.top = `${previewState.y}px`
      box.innerHTML = `${bodyHtml}
        <div class="sp-stash-preview-meta">
          <span class="sp-stash-preview-title">${escapeHtml(item.title)}</span>
          <span>${escapeHtml(rightMeta)}</span>
          ${
            canExpand
              ? '<button type="button" class="sp-stash-preview-expand" data-preview-expand title="独立窗口放大/全屏查看">放大</button>'
              : ''
          }
        </div>`

      const root = container.querySelector('.sp-stash')
      if (root) {
        root.appendChild(box)
        box.addEventListener('pointerdown', (e) => {
          e.stopPropagation()
        })
        box.addEventListener('mouseenter', () => {
          clearTimeout(hidePreviewTimer)
        })
        box.addEventListener('mouseleave', () => {
          scheduleHideHoverPreview()
        })

        box.querySelector('[data-preview-expand]')?.addEventListener('click', (e) => {
          e.stopPropagation()
          void openEnlargedPreview(item)
        })
        box.querySelector('[data-preview-source]')?.addEventListener('click', (e) => {
          e.stopPropagation()
          void openEnlargedPreview(item)
        })
        box.querySelector('[data-media-expand]')?.addEventListener('click', (e) => {
          e.stopPropagation()
          void openEnlargedPreview(item)
        })
        if (item.kind === 'image' || item.kind === 'text') {
          const dblTarget = box.querySelector('.sp-stash-preview-img, .sp-stash-preview-rich')
          dblTarget?.addEventListener('dblclick', (e) => {
            e.stopPropagation()
            void openEnlargedPreview(item)
          })
        }

        if (hasCustomPlayer) {
          const media = box.querySelector('video, audio')
          const toggleBtn = box.querySelector('[data-media-toggle]')
          const seekTrack = box.querySelector('[data-media-seek]')
          const seekFill = box.querySelector('[data-media-fill]')
          const timeEl = box.querySelector('[data-media-time]')
          const muteBtn = box.querySelector('[data-media-mute]')
          const volTrack = box.querySelector('[data-vol-seek]')
          const volFill = box.querySelector('[data-vol-fill]')
          if (media) {
            if (item.kind === 'audio') {
              media.volume = 0.8
            }
            const syncUi = () => {
              const dur = Number.isFinite(media.duration) && media.duration > 0 ? media.duration : 0
              const cur = Number.isFinite(media.currentTime) ? media.currentTime : 0
              const pct = dur > 0 ? Math.min(100, Math.max(0, (cur / dur) * 100)) : 0
              if (seekFill) seekFill.style.width = `${pct.toFixed(2)}%`
              if (timeEl) {
                timeEl.textContent = `${formatDurationClock(cur)} / ${formatDurationClock(dur)}`
              }
              if (toggleBtn) {
                toggleBtn.innerHTML = media.paused ? playSvg : pauseSvg
              }
              if (muteBtn) {
                muteBtn.innerHTML = media.muted || media.volume === 0 ? volOffSvg : volOnSvg
              }
              if (volFill) {
                const vPct = media.muted ? 0 : Math.round((media.volume || 0) * 100)
                volFill.style.width = `${vPct}%`
              }
            }

            const togglePlay = () => {
              if (media.paused) {
                void media.play().catch(() => {})
              } else {
                media.pause()
              }
              syncUi()
            }

            if (item.kind === 'video') {
              media.addEventListener('click', (e) => {
                e.stopPropagation()
                togglePlay()
              })
            }
            toggleBtn?.addEventListener('click', (e) => {
              e.stopPropagation()
              togglePlay()
            })
            muteBtn?.addEventListener('click', (e) => {
              e.stopPropagation()
              if (media.muted || media.volume === 0) {
                media.muted = false
                if (media.volume === 0) media.volume = 0.8
              } else {
                media.muted = true
              }
              syncUi()
            })

            let draggingMode = null
            const applySeekAtClientX = (clientX) => {
              if (!seekTrack) return
              const dur = Number.isFinite(media.duration) && media.duration > 0 ? media.duration : 0
              if (dur <= 0) return
              const rect = seekTrack.getBoundingClientRect()
              const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / Math.max(1, rect.width)))
              media.currentTime = ratio * dur
              syncUi()
            }
            const applyVolAtClientX = (clientX) => {
              if (!volTrack) return
              const rect = volTrack.getBoundingClientRect()
              const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / Math.max(1, rect.width)))
              media.muted = ratio === 0
              media.volume = ratio
              syncUi()
            }

            seekTrack?.addEventListener('pointerdown', (e) => {
              e.stopPropagation()
              draggingMode = 'seek'
              applySeekAtClientX(e.clientX)
            })
            volTrack?.addEventListener('pointerdown', (e) => {
              e.stopPropagation()
              draggingMode = 'vol'
              applyVolAtClientX(e.clientX)
            })

            const onWinMove = (e) => {
              if (draggingMode === 'seek') applySeekAtClientX(e.clientX)
              else if (draggingMode === 'vol') applyVolAtClientX(e.clientX)
            }
            const onWinUp = () => {
              draggingMode = null
            }
            window.addEventListener('pointermove', onWinMove)
            window.addEventListener('pointerup', onWinUp)
            media.addEventListener('timeupdate', syncUi)
            media.addEventListener('loadedmetadata', syncUi)
            media.addEventListener('play', syncUi)
            media.addEventListener('pause', syncUi)
            media.addEventListener('volumechange', syncUi)
            syncUi()

            previewCleanup = () => {
              window.removeEventListener('pointermove', onWinMove)
              window.removeEventListener('pointerup', onWinUp)
              try {
                media.pause()
              } catch {
                // ignore
              }
            }
          }
        }

        const richEl = box.querySelector('.sp-stash-preview-rich')
        if (richEl && richEl.scrollHeight > richEl.clientHeight + 2) {
          const metaRight = box.querySelector('.sp-stash-preview-meta span:last-child')
          if (metaRight) {
            metaRight.textContent = `${metaRight.textContent} · 滚轮滚动`
          }
        }

        const clampBox = () => {
          const r = box.getBoundingClientRect()
          const maxX = Math.max(8, window.innerWidth - r.width - 8)
          const maxY = Math.max(8, window.innerHeight - r.height - 8)
          box.style.left = `${Math.min(Math.max(8, previewState.x), maxX)}px`
          box.style.top = `${Math.min(Math.max(8, previewState.y), maxY)}px`
        }
        clampBox()
        const mediaEl = box.querySelector('img, video')
        if (mediaEl) {
          mediaEl.addEventListener('load', clampBox, { once: true })
          mediaEl.addEventListener('loadedmetadata', clampBox, { once: true })
        }
      }
    }

    function render() {
      const ctxItem = contextMenu ? items.find((i) => i.id === contextMenu.itemId) : null
      const unpinnedCount = items.filter((i) => !i.pinned).length

      const listHtml =
        items.length === 0
          ? `<div class="sp-stash-empty">
              <div>拖入图片、动图、文字或文件暂存</div>
              <div>点击即复制 · 拖出可放到桌面或其它分组</div>
              <div>右键卡片可调整保留上限与窗口高度</div>
            </div>`
          : `<div class="sp-stash-grid">${items
              .map((item) => {
                const pinHtml = item.pinned ? '<span class="sp-stash-tile-pin">钉</span>' : ''
                if (item.kind === 'image') {
                  const mediaUrl = sdk.vault.mediaUrl(item.fileName)
                  const typeTag = `<span class="sp-stash-tile-media-tag">${
                    item.animated ? '动图' : '图片'
                  }</span>`
                  return `<button type="button" class="sp-stash-tile is-image${
                    item.pinned ? ' is-pinned' : ''
                  }" data-item-id="${escapeHtml(item.id)}">
                    ${pinHtml}
                    ${
                      !failedMedia.has(item.fileName)
                        ? `<img class="sp-stash-tile-img" src="${escapeHtml(mediaUrl)}" alt="" draggable="false" />`
                        : '<div class="sp-stash-tile-img-placeholder">丢失</div>'
                    }
                    ${typeTag}
                  </button>`
                }
                if (item.kind === 'video') {
                  const mediaUrl = sdk.vault.mediaUrl(item.fileName)
                  return `<button type="button" class="sp-stash-tile is-image${
                    item.pinned ? ' is-pinned' : ''
                  }" data-item-id="${escapeHtml(item.id)}">
                    ${pinHtml}
                    ${
                      !failedMedia.has(item.fileName)
                        ? `<video class="sp-stash-tile-video" src="${escapeHtml(mediaUrl)}" muted playsinline preload="metadata"></video>`
                        : '<div class="sp-stash-tile-img-placeholder">视频</div>'
                    }
                    <span class="sp-stash-tile-media-tag">▶ 视频</span>
                  </button>`
                }
                if (item.kind === 'text') {
                  return `<button type="button" class="sp-stash-tile${
                    item.pinned ? ' is-pinned' : ''
                  }" data-item-id="${escapeHtml(item.id)}">
                    ${pinHtml}
                    <div class="sp-stash-tile-snippet">${escapeHtml(item.text || item.title)}</div>
                    <div class="sp-stash-tile-foot">
                      <span class="sp-stash-pill ${item.html ? 'is-rich' : 'is-text'}">${
                        item.html ? '富文本' : '文本'
                      }</span>
                    </div>
                  </button>`
                }
                return `<button type="button" class="sp-stash-tile${
                  item.pinned ? ' is-pinned' : ''
                }" data-item-id="${escapeHtml(item.id)}">
                  ${pinHtml}
                  <div class="sp-stash-file-box">
                    <span class="sp-stash-ext">${item.kind === 'audio' ? '音频' : '文件'}</span>
                    <span class="sp-stash-fname">${escapeHtml(item.title)}</span>
                  </div>
                </button>`
              })
              .join('')}</div>`

      const ctxMenuHtml = ctxItem
        ? `<div class="sp-stash-ctx" style="left:${contextMenu.x}px;top:${contextMenu.y}px;">
            ${
              ['image', 'video', 'audio', 'text'].includes(ctxItem.kind)
                ? '<button type="button" class="sp-stash-ctx-btn" data-ctx="enlarge">放大查看（可全屏）</button>'
                : ''
            }
            <button type="button" class="sp-stash-ctx-btn" data-ctx="copy">${
              ctxItem.kind === 'image'
                ? '复制图片'
                : ctxItem.kind === 'text'
                  ? ctxItem.html
                    ? '复制（含格式）'
                    : '复制文本'
                  : '复制文件'
            }</button>
            ${
              ctxItem.kind === 'text' && ctxItem.html
                ? '<button type="button" class="sp-stash-ctx-btn" data-ctx="copy-plain">仅复制纯文本</button>'
                : ''
            }
            <button type="button" class="sp-stash-ctx-btn" data-ctx="pin">${
              ctxItem.pinned ? '取消置顶' : '置顶保护'
            }</button>
            ${
              ctxItem.kind !== 'text'
                ? `<button type="button" class="sp-stash-ctx-btn" data-ctx="open">默认程序打开</button>
                   <button type="button" class="sp-stash-ctx-btn" data-ctx="reveal">在文件夹中显示</button>`
                : ''
            }
            <div class="sp-stash-ctx-div"></div>
            <button type="button" class="sp-stash-ctx-btn is-danger" data-ctx="delete">删除条目</button>
            ${
              unpinnedCount > 0
                ? '<button type="button" class="sp-stash-ctx-btn is-danger" data-ctx="clear-unpinned">清空未置顶</button>'
                : ''
            }
          </div>`
        : ''

      container.innerHTML = `<div class="sp-stash">
        <div class="sp-stash-bar">
          <div class="sp-stash-meta">
            <span class="sp-stash-count">${items.length} / ${config.maxItems}</span>
            <span class="sp-stash-hint">右键卡片可调设置</span>
          </div>
          <button type="button" class="sp-stash-btn" data-act="paste">粘贴存入</button>
        </div>
        <div class="sp-stash-scroll is-${config.heightMode}">${listHtml}</div>
        ${ctxMenuHtml}
      </div>`

      container.querySelector('[data-act="paste"]')?.addEventListener('click', (e) => {
        e.stopPropagation()
        void pasteFromClipboard()
      })

      container.querySelectorAll('[data-item-id]').forEach((btn) => {
        const id = btn.getAttribute('data-item-id')
        const item = items.find((i) => i.id === id)
        if (!item) return

        const mediaEl = btn.querySelector('img, video')
        if (mediaEl && item.fileName) {
          mediaEl.addEventListener(
            'error',
            () => {
              failedMedia.add(item.fileName)
              render()
            },
            { once: true },
          )
        }

        btn.addEventListener('mouseenter', () => {
          if (pendingDrag || dragTriggered || contextMenu) return
          clearTimeout(hidePreviewTimer)
          clearTimeout(previewTimer)
          previewTimer = setTimeout(() => {
            if (disposed || pendingDrag || dragTriggered || contextMenu) return
            const rect = btn.getBoundingClientRect()
            previewState = {
              itemId: item.id,
              x: rect.left,
              y: rect.bottom + 6,
            }
            renderPreviewEl()
          }, 200)
        })

        btn.addEventListener('mouseleave', () => {
          scheduleHideHoverPreview()
        })

        btn.addEventListener('pointerdown', (e) => {
          hideHoverPreview()
          if (e.button !== 0) return
          contextMenu = null
          dragTriggered = false
          pendingDrag = {
            item,
            downX: e.clientX,
            downY: e.clientY,
            rect: btn.getBoundingClientRect(),
          }
        })

        btn.addEventListener('contextmenu', (e) => {
          e.preventDefault()
          e.stopPropagation()
          hideHoverPreview()
          pendingDrag = null
          const menuW = 172
          const menuH = item.kind === 'text' ? (item.html ? 214 : 180) : 238
          const x = Math.min(Math.max(8, e.clientX), Math.max(8, window.innerWidth - menuW - 8))
          const y = Math.min(Math.max(8, e.clientY), Math.max(8, window.innerHeight - menuH - 8))
          contextMenu = { itemId: item.id, x, y }
          render()
        })
      })

      if (ctxItem) {
        container.querySelectorAll('[data-ctx]').forEach((btn) => {
          btn.addEventListener('pointerdown', (e) => e.stopPropagation())
          btn.addEventListener('click', async (e) => {
            e.stopPropagation()
            const act = btn.getAttribute('data-ctx')
            contextMenu = null
            if (act === 'enlarge') {
              render()
              await openEnlargedPreview(ctxItem)
            } else if (act === 'copy') {
              render()
              await copyItem(ctxItem, false)
            } else if (act === 'copy-plain') {
              render()
              await copyItem(ctxItem, true)
            } else if (act === 'pin') {
              items = items.map((i) =>
                i.id === ctxItem.id ? { ...i, pinned: !i.pinned } : i,
              )
              items.sort((a, b) => Number(Boolean(b.pinned)) - Number(Boolean(a.pinned)))
              await persistItems()
              render()
            } else if (act === 'open' && ctxItem.fileName) {
              render()
              await sdk.vault.openFile(ctxItem.fileName, false)
            } else if (act === 'reveal' && ctxItem.fileName) {
              render()
              await sdk.vault.openFile(ctxItem.fileName, true)
            } else if (act === 'delete') {
              await deleteItemsWithUndo([ctxItem.id], `已删除「${ctxItem.title}」`)
            } else if (act === 'clear-unpinned') {
              const targetIds = items.filter((i) => !i.pinned).map((i) => i.id)
              await deleteItemsWithUndo(targetIds, `已清空 ${targetIds.length} 条未置顶内容`)
            }
          })
        })
      }

      if (previewState) {
        renderPreviewEl()
      }
    }

    unlistenDrop = sdk.drag.onExternalDrop(async (payload) => {
      await ingestExternalPayload(payload)
    })

    unlistenConfig = sdk.onConfigChange(async (rawCfg) => {
      const nextCfg = normalizeConfig(rawCfg)
      if (!nextCfg) return
      const capChanged = nextCfg.maxItems !== config.maxItems
      const hChanged = nextCfg.heightMode !== config.heightMode
      if (!capChanged && !hChanged) return
      config = nextCfg
      syncCardMenu()
      if (capChanged) {
        const evicted = await enforceCapacity()
        if (evicted > 0) {
          await persistItems()
          sdk.toast.show(`已调整上限为 ${config.maxItems} 条`, 'info', 5500, {
            label: '撤回',
            onClick: () => {
              void undoLastDelete()
            },
          })
        }
      }
      render()
    })

    unlistenAction = sdk.onCardAction(async (actionId) => {
      if (actionId === 'stash:paste') {
        await pasteFromClipboard()
      } else if (actionId === 'stash:clear-unpinned') {
        const targetIds = items.filter((i) => !i.pinned).map((i) => i.id)
        if (targetIds.length === 0) {
          sdk.toast.show('暂无可清空的未置顶条目')
          return
        }
        await deleteItemsWithUndo(targetIds, `已清空 ${targetIds.length} 条未置顶内容`)
      } else if (actionId.startsWith('stash-cap:')) {
        const cap = Number(actionId.slice('stash-cap:'.length))
        if (CAPACITIES.includes(cap)) {
          config = { ...config, maxItems: cap }
          syncCardMenu()
          const evicted = await enforceCapacity()
          if (evicted > 0) {
            await persistItems()
          }
          await sdk.updateConfig({ maxItems: cap })
          render()
          sdk.toast.show(`已将上限设为 ${cap} 条`, 'success')
        }
      } else if (actionId.startsWith('stash-height:')) {
        const hm = actionId.slice('stash-height:'.length)
        const names = { compact: '紧凑窗口', medium: '标准窗口', tall: '加高窗口' }
        if (names[hm]) {
          config = { ...config, heightMode: hm }
          syncCardMenu()
          await sdk.updateConfig({ heightMode: hm })
          render()
          sdk.toast.show(`已切换为${names[hm]}`)
        }
      }
    })

    window.addEventListener('pointermove', onDocPointerMove)
    window.addEventListener('pointerup', onDocPointerUp)
    window.addEventListener('pointercancel', onDocPointerUp)
    window.addEventListener('pointerdown', onDocPointerDownOutside)
    window.addEventListener('keydown', onDocKeyDown)
    window.addEventListener('wheel', onWindowWheel, { passive: false })

    unlistenSearchExec = sdk.search?.onExecute(async (itemId) => {
      const target = items.find((i) => i.id === itemId)
      if (!target) return
      await copyItem(target, false, true)
    })

    syncCardMenu()
    syncSearchIndex()
    hydrateAllPaths()
    void hydrateAnimatedFlags()
    render()

    this._cleanup = () => {
      disposed = true
      clearTimeout(previewTimer)
      clearTimeout(hidePreviewTimer)
      previewCleanup?.()
      previewCleanup = null
      unlistenDrop?.()
      unlistenConfig?.()
      unlistenAction?.()
      unlistenSearchExec?.()
      window.removeEventListener('pointermove', onDocPointerMove)
      window.removeEventListener('pointerup', onDocPointerUp)
      window.removeEventListener('pointercancel', onDocPointerUp)
      window.removeEventListener('pointerdown', onDocPointerDownOutside)
      window.removeEventListener('keydown', onDocKeyDown)
      window.removeEventListener('wheel', onWindowWheel)
      resolvedPaths.clear()
      failedMedia.clear()
    }
  },
  unmount() {
    this._cleanup?.()
  },
}
