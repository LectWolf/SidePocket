import { reactive } from 'vue'
import { ipc } from '@/services/ipc'

const iconMap = reactive<Record<string, string>>({})
const inflight = new Set<string>()

export function useFileIcons() {
  async function ensureIcons(paths: string[]) {
    const needed = paths.filter((p) => p && !iconMap[p] && !inflight.has(p))
    if (needed.length === 0) return

    for (const p of needed) inflight.add(p)
    try {
      const batch = await ipc.getFileIcons(needed)
      for (const [k, v] of Object.entries(batch)) {
        iconMap[k] = v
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
