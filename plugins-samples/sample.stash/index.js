const STORAGE_ITEMS = 'items'
const STORAGE_CONFIG = 'config'
const CAPACITIES = [10, 20, 50, 100]
const HEIGHT_MODES = [
  { id: 'compact', label: '矮' },
  { id: 'medium', label: '中' },
  { id: 'tall', label: '高' },
]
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

export default {
  async mount(container, sdk) {
    let items = []
    let config = { maxItems: 20, heightMode: 'medium' }
    let undoStack = []
    let capacityMenuOpen = false
    let contextMenu = null // { itemId, x, y }
    let disposed = false

    const previewUrls = new Map() // fileName -> objectURL
    const resolvedPaths = new Map() // fileName -> absolute disk path
    const loadingPreviews = new Set()

    let pendingDrag = null // { item, downX, downY, rect }
    let dragTriggered = false
    let unlistenDrop = null

    const [savedItems, savedConfig] = await Promise.all([
      sdk.storage.get(STORAGE_ITEMS),
      sdk.storage.get(STORAGE_CONFIG),
    ])
    if (Array.isArray(savedItems)) {
      items = savedItems
    }
    if (savedConfig && typeof savedConfig === 'object') {
      const cap = Number(savedConfig.maxItems)
      const hm = String(savedConfig.heightMode || 'medium')
      config = {
        maxItems: CAPACITIES.includes(cap) ? cap : 20,
        heightMode: HEIGHT_MODES.some((m) => m.id === hm) ? hm : 'medium',
      }
    }
    if (disposed) return

    async function persistItems() {
      await sdk.storage.set(STORAGE_ITEMS, items)
    }

    async function persistConfig() {
      await sdk.storage.set(STORAGE_CONFIG, config)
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
      // 先保留置顶，再从新到旧保留普通条目
      const pinned = items.filter((i) => i.pinned)
      const normal = items.filter((i) => !i.pinned)
      const normalLimit = Math.max(0, config.maxItems - pinned.length)
      keep.push(...pinned, ...normal.slice(0, normalLimit))
      evicted.push(...normal.slice(normalLimit))
      if (keep.length > config.maxItems) {
        evicted.push(...keep.slice(config.maxItems))
        items = keep.slice(0, config.maxItems)
      } else {
        // 保持原有相对排序（置顶优先）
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
      if (item.kind === 'image' && !previewUrls.has(item.fileName) && !loadingPreviews.has(item.fileName)) {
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

    async function copyItem(item) {
      try {
        if (item.kind === 'text') {
          await sdk.clipboard.copyText(item.text || '')
          sdk.toast.show('已复制文本到剪贴板', 'success')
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
              title: rawName.slice(0, 48) || `网页图片 ${formatTime(Date.now())}`,
              fileName: info.fileName,
              mime: info.mime,
              sizeBytes: info.sizeBytes,
              pinned: false,
              createdAt: Date.now(),
            })
            sdk.toast.show('已保存网页图片', 'success')
            return
          } catch (fetchErr) {
            // 若目标图床防盗链导致下载失败，优雅降级为暂存图片链接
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
              sdk.toast.show(`图片抓取受限，已暂存图片链接`, 'warning')
              return
            }
            throw fetchErr
          }
        }

        const rawText = (payload.text || payload.url || '').trim()
        if (rawText) {
          const firstLine = rawText.split(/\r?\n/).find((l) => l.trim()) || rawText
          await addItemAndSave({
            id: `st-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            kind: 'text',
            title: firstLine.trim().slice(0, 48),
            text: rawText,
            pinned: false,
            createdAt: Date.now(),
          })
          sdk.toast.show('已暂存文本', 'success')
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
          imageBase64: clip.imageBase64,
        })
      } catch (err) {
        sdk.toast.show(`读取剪贴板失败: ${String(err)}`, 'danger')
      }
    }

    async function startItemDrag(item, clientX, clientY, rect) {
      const offsetX = Math.max(10, Math.min(rect.width - 10, clientX - rect.left))
      const offsetY = Math.max(8, Math.min(rect.height - 8, clientY - rect.top))
      if (item.kind === 'text') {
        sdk.drag.start({
          dragKind: 'text',
          title: item.title,
          textContent: item.text || '',
          clientX,
          clientY,
          offsetX,
          offsetY,
          width: rect.width,
          height: rect.height,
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
        width: rect.width,
        height: rect.height,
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
      let changed = false
      if (capacityMenuOpen) {
        capacityMenuOpen = false
        changed = true
      }
      if (contextMenu) {
        contextMenu = null
        changed = true
      }
      if (changed) render()
    }

    function onDocKeyDown(e) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && undoStack.length > 0) {
        const tag = (e.target && e.target.tagName) || ''
        if (tag !== 'INPUT' && tag !== 'TEXTAREA') {
          e.preventDefault()
          void undoLastDelete()
        }
      } else if (e.key === 'Escape' && (contextMenu || capacityMenuOpen)) {
        contextMenu = null
        capacityMenuOpen = false
        render()
      }
    }

    function render() {
      const currentHeight = HEIGHT_MODES.find((m) => m.id === config.heightMode) || HEIGHT_MODES[1]
      const ctxItem = contextMenu ? items.find((i) => i.id === contextMenu.itemId) : null
      const unpinnedCount = items.filter((i) => !i.pinned).length

      const listHtml =
        items.length === 0
          ? `<div class="sp-stash-empty">
              <div>从浏览器直接拖入图片、文字或本地文件</div>
              <div>点击条目直接复制 · 拖出到桌面或其他分组不销毁</div>
            </div>`
          : items
              .map((item) => {
                const thumbUrl = item.kind === 'image' ? previewUrls.get(item.fileName) : null
                const thumbHtml =
                  item.kind === 'image'
                    ? `<div class="sp-stash-thumb">${
                        thumbUrl
                          ? `<img src="${escapeHtml(thumbUrl)}" alt="" draggable="false" />`
                          : `<span style="font-size:10px;color:var(--sp-text-muted)">IMG</span>`
                      }</div>`
                    : item.kind === 'text'
                      ? `<div class="sp-stash-badge is-text">TXT</div>`
                      : `<div class="sp-stash-badge">${escapeHtml(extBadge(item.title))}</div>`

                const subText =
                  item.kind === 'text'
                    ? item.text || ''
                    : `${formatSize(item.sizeBytes)}${item.sizeBytes ? ' · ' : ''}${formatTime(item.createdAt)}`

                return `<button type="button" class="sp-stash-item${item.pinned ? ' is-pinned' : ''}" data-item-id="${escapeHtml(item.id)}" title="点击复制 · 拖出存放">
                  ${thumbHtml}
                  <div class="sp-stash-body">
                    <div class="sp-stash-title-row">
                      <span class="sp-stash-title">${escapeHtml(item.title)}</span>
                      ${item.pinned ? '<span class="sp-stash-pin">置顶</span>' : ''}
                    </div>
                    <div class="sp-stash-sub">${escapeHtml(subText)}</div>
                  </div>
                </button>`
              })
              .join('')

      const ctxMenuHtml = ctxItem
        ? `<div class="sp-stash-ctx" style="left:${contextMenu.x}px;top:${contextMenu.y}px;">
            <button type="button" class="sp-stash-ctx-btn" data-ctx="copy">复制${
              ctxItem.kind === 'image' ? '图片' : ctxItem.kind === 'text' ? '文本' : '文件'
            }</button>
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
            ${
              undoStack.length > 0
                ? '<button type="button" class="sp-stash-btn is-accent" data-act="undo">撤回</button>'
                : ''
            }
          </div>
          <div class="sp-stash-actions">
            <button type="button" class="sp-stash-btn is-accent" data-act="paste" title="从系统剪贴板读取图片、文件或文本">粘贴存入</button>
            <button type="button" class="sp-stash-btn" data-act="height" title="切换滚动区高度">高·${currentHeight.label}</button>
            <div class="sp-stash-cap-wrap">
              <button type="button" class="sp-stash-btn" data-act="cap-toggle" title="设置最多保留条数">上限 ${config.maxItems}</button>
              ${
                capacityMenuOpen
                  ? `<div class="sp-stash-popover">
                      ${CAPACITIES.map(
                        (cap) =>
                          `<button type="button" class="sp-stash-pop-item${
                            config.maxItems === cap ? ' is-active' : ''
                          }" data-cap="${cap}"><span>保留 ${cap} 条</span>${
                            config.maxItems === cap ? '<span>✓</span>' : ''
                          }</button>`,
                      ).join('')}
                    </div>`
                  : ''
              }
            </div>
          </div>
        </div>
        <div class="sp-stash-scroll is-${currentHeight.id}">${listHtml}</div>
        ${ctxMenuHtml}
      </div>`

      container.querySelector('[data-act="paste"]')?.addEventListener('click', (e) => {
        e.stopPropagation()
        void pasteFromClipboard()
      })
      container.querySelector('[data-act="undo"]')?.addEventListener('click', (e) => {
        e.stopPropagation()
        void undoLastDelete()
      })
      container.querySelector('[data-act="height"]')?.addEventListener('click', async (e) => {
        e.stopPropagation()
        const idx = HEIGHT_MODES.findIndex((m) => m.id === config.heightMode)
        const next = HEIGHT_MODES[(idx + 1) % HEIGHT_MODES.length]
        config.heightMode = next.id
        await persistConfig()
        render()
      })
      container.querySelector('[data-act="cap-toggle"]')?.addEventListener('click', (e) => {
        e.stopPropagation()
        capacityMenuOpen = !capacityMenuOpen
        contextMenu = null
        render()
      })
      container.querySelectorAll('[data-cap]').forEach((btn) => {
        btn.addEventListener('click', async (e) => {
          e.stopPropagation()
          const cap = Number(btn.getAttribute('data-cap'))
          if (CAPACITIES.includes(cap)) {
            config.maxItems = cap
            capacityMenuOpen = false
            const evicted = await enforceCapacity()
            await persistConfig()
            if (evicted > 0) await persistItems()
            render()
            sdk.toast.show(
              evicted > 0 ? `上限已调为 ${cap} 条，旧条目可点击撤回` : `上限已设为 ${cap} 条`,
            )
          }
        })
      })

      container.querySelectorAll('[data-item-id]').forEach((btn) => {
        const id = btn.getAttribute('data-item-id')
        const item = items.find((i) => i.id === id)
        if (!item) return

        btn.addEventListener('pointerdown', (e) => {
          if (e.button !== 0) return
          capacityMenuOpen = false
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
          pendingDrag = null
          capacityMenuOpen = false
          const menuW = 156
          const menuH = item.kind === 'text' ? 148 : 206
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
              await copyItem(ctxItem)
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
    }

    unlistenDrop = sdk.drag.onExternalDrop(async (payload) => {
      await ingestExternalPayload(payload)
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
      unlistenDrop?.()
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
