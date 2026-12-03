import { ipc } from '@/services/ipc'

let bootstrapped = false

export function bootstrapNonNativeWindow() {
  if (bootstrapped) return
  bootstrapped = true

  // 全局禁止浏览器默认右键菜单，全部交由 SpContextMenu 接管
  window.addEventListener('contextmenu', (e) => {
    e.preventDefault()
  })

  // 同步系统亮暗主题到后端，保证三窗口与 DWM Acrylic 实时一致
  const media = window.matchMedia('(prefers-color-scheme: dark)')
  const report = () => {
    void ipc.reportSystemTheme(media.matches)
  }
  report()
  media.addEventListener('change', report)
}
