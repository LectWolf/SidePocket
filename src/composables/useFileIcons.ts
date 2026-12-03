import { reactive } from 'vue'
import { ipc } from '@/services/ipc'

const MAX_MEMORY_ICONS = 240
const iconMap = reactive<Record<string, string>>({})
const lruKeys: string[] = []
const inflight = new Set<string>()

function putCachedIcon(path: string, dataUrl: string) {
  const existingIdx = lruKeys.indexOf(path)
  if (existingIdx >= 0) {
    lruKeys.splice(existingIdx, 1)
  }
  lruKeys.push(path)
  iconMap[path] = dataUrl

  while (lruKeys.length > MAX_MEMORY_ICONS) {
    const oldest = lruKeys.shift()
    if (oldest) {
      delete iconMap[oldest]
    }
  }
}

export function useFileIcons() {
  async function ensureIcons(paths: string[]) {
    const needed = paths.filter((p) => p && !iconMap[p] && !inflight.has(p))
    if (needed.length === 0) return

    for (const p of needed) inflight.add(p)
    try {
      const batch = await ipc.getFileIcons(needed)
      for (const [k, v] of Object.entries(batch)) {
        putCachedIcon(k, v)
      }
    } catch {
      // 忽略单个图标提取错误，UI 回退为优雅默认图标
    } finally {
      for (const p of needed) inflight.delete(p)
    }
  }

  function getIcon(path: string): string | undefined {
    return iconMap[path]
  }

  return {
    iconMap,
    ensureIcons,
    getIcon,
  }
}
