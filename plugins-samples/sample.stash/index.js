const STORAGE_ITEMS = 'items'
const STORAGE_CONFIG = 'config'
const CAPACITIES = [10, 20, 50, 100]
const HEIGHT_MODES = ['compact', 'medium', 'tall']
const MAX_UNDO_STACK = 20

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

function base64ToBlob(b64, mime = 'image/png') {
  const raw = atob(b64)
  const arr = new Uint8Array(raw.length)
  for (let i = 0; i < raw.length; i++) {
    arr[i] = raw.charCodeAt(i)
  }
  return new Blob([arr], { type: mime })
}

async function imageUrlToPngBase64(srcUrl) {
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
  const dataUrl = canvas.toDataURL('image/png')
  const comma = dataUrl.indexOf(',')
  return comma >= 0 ? dataUrl.slice(comma + 1) : dataUrl
}

function extBadge(name) {
  const m = String(name || '').match(/\.([^.]+)$/)
  return m ? m[1].slice(0, 4).toUpperCase() : 'FILE'
}

function extractHtmlFragment(rawHtml) {
  const s = String(rawHtml || '').trim()
  if (!s) return ''
  const startMarker = '<!--StartFragment-->'
  const endMarker = '<!--EndFragment-->'
  const idx = s.indexOf(startMarker)
  if (idx >= 0) {
    const after = s.slice(idx + startMarker.length)
    const endIdx = after.indexOf(endMarker)
    return (endIdx >= 0 ? after.slice(0, endIdx) : after).trim()
  }
  return s
}

function sanitizeRichHtml(rawHtml) {
  const frag = extractHtmlFragment(rawHtml)
  if (!frag) return ''
  try {
    const parser = new DOMParser()
    const doc = parser.parseFromString(frag, 'text/html')
    doc
      .querySelectorAll('script, style, iframe, object, embed, link, meta, base')
      .forEach((el) => el.remove())

    const allowedStyleProps = new Set([
      'color',
      'background-color',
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
            .map((part) => part.trim())
            .filter((part) => {
              const colon = part.indexOf(':')
              if (colon <= 0) return false
              const prop = part.slice(0, colon).trim().toLowerCase()
              return allowedStyleProps.has(prop)
            })
            .join('; ')
          if (kept) el.setAttribute('style', kept)
          else el.removeAttribute('style')
        } else if (
          name !== 'href' &&
          name !== 'color' &&
          name !== 'face' &&
          name !== 'colspan' &&
          name !== 'rowspan'
        ) {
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
    let disposed = false

    const previewUrls = new Map() // fileName -> objectURL
    const resolvedPaths = new Map() // fileName -> absolute disk path
    const loadingPreviews = new Set()

    let pendingDrag = null // { item, downX, downY, rect }
    let dragTriggered = false
    let unlistenDrop = null
    let unlistenConfig = null
    let unlistenAction = null

    function normalizeConfig(raw) {
      if (!raw || typeof raw !== 'object') return null
      const cap = Number(raw.maxItems)
      const hm = String(raw.heightMode || '')
      return {
        maxItems: CAPACITIES.includes(cap) ? cap : 20,
        heightMode: HEIGHT_MODES.includes(hm) ? hm : 'medium',
      }
    }

    const [savedItems, savedLegacyCfg] = await Promise.all([
      sdk.storage.get(STORAGE_ITEMS),
      sdk.storage.get(STORAGE_CONFIG),
    ])
    if (Array.isArray(savedItems)) {
      items = savedItems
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

    async function persistItems() {
      await sdk.storage.set(STORAGE_ITEMS, items)
    }

    function revokePreview(fileName) {
      const url = previewUrls.get(fileName)
      if (url) {
        URL.revokeObjectURL(url)
        previewUrls.delete(fileName)
      }
      resolvedPaths.delete(fileName)
    }

    async function purgeVaultFiles(list) {
      for (const it of list) {
        if (it.fileName) {
          revokePreview(it.fileName)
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

    async function addItemAndSave(newItem) {
      const pinned = items.filter((i) => i.pinned)
      const normal = items.filter((i) => !i.pinned)
      items = [...pinned, newItem, ...normal]
      await enforceCapacity()
      await persistItems()
      void hydrateItemMetadata(newItem)
      render()
    }

    async function hydrateItemMetadata(item) {
      if (!item.fileName || disposed) return
      if (!resolvedPaths.has(item.fileName)) {
        try {
          const full = await sdk.vault.resolvePath(item.fileName)
          if (!disposed && full) {
            resolvedPaths.set(item.fileName, full)
          }
        } catch {
          // ignore resolve failure
        }
      }
      if (
        item.kind === 'image' &&
        !previewUrls.has(item.fileName) &&
        !loadingPreviews.has(item.fileName)
      ) {
        loadingPreviews.add(item.fileName)
        try {
          const b64 = await sdk.vault.readBase64(item.fileName)
          if (disposed) return
          const blob = base64ToBlob(b64, item.mime || 'image/png')
          const url = URL.createObjectURL(blob)
          previewUrls.set(item.fileName, url)
          render()
        } catch {
          // ignore preview load failure
        } finally {
          loadingPreviews.delete(item.fileName)
        }
      }
    }

    function hydrateAll() {
      for (const it of items) {
        void hydrateItemMetadata(it)
      }
    }

    function hideHoverPreview() {
      clearTimeout(previewTimer)
      if (previewState) {
        previewState = null
        renderPreviewEl()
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
      hydrateAll()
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

    async function copyItem(item, plainOnly = false) {
      try {
        if (item.kind === 'text') {
          const htmlToCopy = !plainOnly && item.html ? item.html : undefined
          await sdk.clipboard.copyText(item.text || '', htmlToCopy)
          sdk.toast.show(htmlToCopy ? '已复制文本（含格式）' : '已复制文本', 'success')
          return
        }
        if (item.kind === 'image') {
          let url = previewUrls.get(item.fileName)
          const b64 = await sdk.vault.readBase64(item.fileName)
          let pngB64 = b64
          if (item.mime && item.mime !== 'image/png') {
            if (!url) {
              const blob = base64ToBlob(b64, item.mime)
              url = URL.createObjectURL(blob)
              previewUrls.set(item.fileName, url)
            }
            pngB64 = await imageUrlToPngBase64(url)
          }
          const fullPath =
            resolvedPaths.get(item.fileName) ||
            (await sdk.vault.resolvePath(item.fileName).catch(() => undefined))
          await sdk.clipboard.copyImage(pngB64, fullPath)
          sdk.toast.show('已复制图片到剪贴板', 'success')
          return
        }
        const fullPath =
          resolvedPaths.get(item.fileName) || (await sdk.vault.resolvePath(item.fileName))
        await sdk.clipboard.copyFiles([fullPath])
        sdk.toast.show(`已复制文件「${item.title}」`, 'success')
      } catch (err) {
        sdk.toast.show(`复制失败: ${String(err)}`, 'danger')
      }
    }

    async function ingestExternalPayload(payload) {
      try {
        if (Array.isArray(payload.paths) && payload.paths.length > 0) {
          let count = 0
          for (const p of payload.paths) {
            const info = await sdk.vault.importFile(p)
            const nameOnly = p.split(/[/\\]/).pop() || info.fileName
            await addItemAndSave({
              id: `st-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
              kind: info.isImage ? 'image' : 'file',
              title: nameOnly,
              fileName: info.fileName,
              mime: info.mime,
              sizeBytes: info.sizeBytes,
              pinned: false,
              createdAt: Date.now(),
            })
            count += 1
          }
          if (count > 0) {
            sdk.toast.show(`已暂存 ${count} 项文件`, 'success')
          }
          return
        }

        if (payload.imageBase64) {
          const fileName = `img-${Date.now()}-${Math.random().toString(36).slice(2, 5)}.png`
          await sdk.vault.writeBase64(fileName, payload.imageBase64)
          await addItemAndSave({
            id: `st-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            kind: 'image',
            title: `图片 ${formatTime(Date.now())}`,
            fileName,
            mime: 'image/png',
            sizeBytes: Math.round((payload.imageBase64.length * 3) / 4),
            pinned: false,
            createdAt: Date.now(),
          })
          sdk.toast.show('已暂存图片', 'success')
          return
        }

        if (payload.imageSrc) {
          try {
            const info = await sdk.vault.fetchImageUrl(payload.imageSrc, payload.url || undefined)
            const rawName = payload.imageSrc.split('?')[0].split('/').pop() || info.fileName
            await addItemAndSave({
              id: `st-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
              kind: 'image',
              title: rawName.slice(0, 48) || `图片 ${formatTime(Date.now())}`,
              fileName: info.fileName,
              mime: info.mime,
              sizeBytes: info.sizeBytes,
              pinned: false,
              createdAt: Date.now(),
            })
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
        const clip = await sdk.clipboard.read()
        if (!clip || clip.kind === 'empty') {
          sdk.toast.show('剪贴板里暂无可存入的内容', 'warning')
          return
        }
        await ingestExternalPayload({
          type: 'drop',
          kind: clip.kind,
          paths: clip.paths || [],
          text: clip.text,
          html: clip.html,
          imageBase64: clip.imageBase64,
        })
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
      let fullPath = resolvedPaths.get(item.fileName)
      if (!fullPath && item.fileName) {
        try {
          fullPath = await sdk.vault.resolvePath(item.fileName)
          resolvedPaths.set(item.fileName, fullPath)
        } catch (err) {
          sdk.toast.show(`无法定位文件: ${String(err)}`, 'danger')
          return
        }
      }
      if (!fullPath) return
      sdk.drag.start({
        dragKind: 'file',
        title: item.title,
        filePath: fullPath,
        isDir: false,
        previewUrl: item.kind === 'image' ? previewUrls.get(item.fileName) : undefined,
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

    function renderPreviewEl() {
      const prevEl = container.querySelector('.sp-stash-preview')
      if (prevEl) prevEl.remove()
      if (!previewState) return
      const item = items.find((i) => i.id === previewState.itemId)
      if (!item) return

      let bodyHtml = ''
      if (item.kind === 'image') {
        const thumbUrl = previewUrls.get(item.fileName)
        bodyHtml = thumbUrl
          ? `<img class="sp-stash-preview-img" src="${escapeHtml(thumbUrl)}" alt="" />`
          : `<div class="sp-stash-preview-rich">正在加载图片预览...</div>`
      } else if (item.kind === 'text') {
        const inner = item.html
          ? sanitizeRichHtml(item.html)
          : escapeHtml(item.text || '').replace(/\r?\n/g, '<br>')
        bodyHtml = `<div class="sp-stash-preview-rich">${inner}</div>`
      } else {
        bodyHtml = `<div class="sp-stash-preview-rich">${escapeHtml(item.title)}</div>`
      }

      const rightMeta =
        item.kind === 'text'
          ? `${(item.text || '').length} 字${item.html ? ' · 含格式' : ''}`
          : `${formatSize(item.sizeBytes)}${item.sizeBytes ? ' · ' : ''}${formatTime(item.createdAt)}`

      const box = document.createElement('div')
      box.className = 'sp-stash-preview'
      box.style.left = `${previewState.x}px`
      box.style.top = `${previewState.y}px`
      box.innerHTML = `${bodyHtml}
        <div class="sp-stash-preview-meta">
          <span class="sp-stash-preview-title">${escapeHtml(item.title)}</span>
          <span>${escapeHtml(rightMeta)}</span>
        </div>`

      const root = container.querySelector('.sp-stash')
      if (root) {
        root.appendChild(box)
        // 根据渲染后的真实宽高防止溢出右侧或底部窗口边界
        const r = box.getBoundingClientRect()
        const maxX = Math.max(8, window.innerWidth - r.width - 8)
        const maxY = Math.max(8, window.innerHeight - r.height - 8)
        box.style.left = `${Math.min(Math.max(8, previewState.x), maxX)}px`
        box.style.top = `${Math.min(Math.max(8, previewState.y), maxY)}px`
      }
    }

    function render() {
      const ctxItem = contextMenu ? items.find((i) => i.id === contextMenu.itemId) : null
      const unpinnedCount = items.filter((i) => !i.pinned).length

      const listHtml =
        items.length === 0
          ? `<div class="sp-stash-empty">
              <div>拖入图片、文字或文件暂存</div>
              <div>点击即复制 · 拖出可放到桌面或其它分组</div>
              <div>右键卡片可调整保留上限与窗口高度</div>
            </div>`
          : `<div class="sp-stash-grid">${items
              .map((item) => {
                const pinHtml = item.pinned ? '<span class="sp-stash-tile-pin">钉</span>' : ''
                if (item.kind === 'image') {
                  const thumbUrl = previewUrls.get(item.fileName)
                  return `<button type="button" class="sp-stash-tile is-image${
                    item.pinned ? ' is-pinned' : ''
                  }" data-item-id="${escapeHtml(item.id)}">
                    ${pinHtml}
                    ${
                      thumbUrl
                        ? `<img class="sp-stash-tile-img" src="${escapeHtml(thumbUrl)}" alt="" draggable="false" />`
                        : '<div class="sp-stash-tile-img-placeholder">IMG</div>'
                    }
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
                    <span class="sp-stash-ext">${escapeHtml(extBadge(item.title))}</span>
                    <span class="sp-stash-fname">${escapeHtml(item.title)}</span>
                  </div>
                </button>`
              })
              .join('')}</div>`

      const ctxMenuHtml = ctxItem
        ? `<div class="sp-stash-ctx" style="left:${contextMenu.x}px;top:${contextMenu.y}px;">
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

        btn.addEventListener('mouseenter', () => {
          if (pendingDrag || dragTriggered || contextMenu) return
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
          }, 220)
        })

        btn.addEventListener('mouseleave', () => {
          hideHoverPreview()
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
          const menuW = 166
          const menuH = item.kind === 'text' ? (item.html ? 182 : 148) : 206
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
            if (act === 'copy') {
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
      }
    })

    window.addEventListener('pointermove', onDocPointerMove)
    window.addEventListener('pointerup', onDocPointerUp)
    window.addEventListener('pointercancel', onDocPointerUp)
    window.addEventListener('pointerdown', onDocPointerDownOutside)
    window.addEventListener('keydown', onDocKeyDown)

    hydrateAll()
    render()

    this._cleanup = () => {
      disposed = true
      clearTimeout(previewTimer)
      unlistenDrop?.()
      unlistenConfig?.()
      unlistenAction?.()
      window.removeEventListener('pointermove', onDocPointerMove)
      window.removeEventListener('pointerup', onDocPointerUp)
      window.removeEventListener('pointercancel', onDocPointerUp)
      window.removeEventListener('pointerdown', onDocPointerDownOutside)
      window.removeEventListener('keydown', onDocKeyDown)
      for (const url of previewUrls.values()) {
        URL.revokeObjectURL(url)
      }
      previewUrls.clear()
      resolvedPaths.clear()
    }
  },
  unmount() {
    this._cleanup?.()
  },
}
