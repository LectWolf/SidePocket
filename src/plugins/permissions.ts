export type PermissionRiskLevel = 'normal' | 'elevated' | 'high'

export interface PluginPermissionMeta {
  key: string
  label: string
  description: string
  risk: PermissionRiskLevel
}

export const PLUGIN_PERMISSION_META: Record<string, PluginPermissionMeta> = {
  storage: {
    key: 'storage',
    label: '扩展存储',
    description: '读写本扩展独立隔离的配置与数据文件',
    risk: 'normal',
  },
  vault: {
    key: 'vault',
    label: '收纳空间',
    description: '在当前托管空间的专属扩展目录读写媒体与文件',
    risk: 'normal',
  },
  clipboard: {
    key: 'clipboard',
    label: '剪贴板',
    description: '读取当前剪贴板内容并写入文本、图片或文件',
    risk: 'normal',
  },
  drag: {
    key: 'drag',
    label: '拖拽交互',
    description: '接收外部拖入内容并发起原生系统拖出操作',
    risk: 'normal',
  },
  toast: {
    key: 'toast',
    label: '消息提示',
    description: '在侧栏或设置窗口中弹出通知与可撤回提示条',
    risk: 'normal',
  },
  notify: {
    key: 'notify',
    label: '系统通知',
    description: '发送自绘悬浮或系统级桌面消息提示（支持富文本、图片、进度条与交互按钮）',
    risk: 'normal',
  },
  net: {
    key: 'net',
    label: '网络访问',
    description: '直接执行 DNS 解析（含 SRV/A）、TCP/UDP 套接字通信与 HTTP 请求',
    risk: 'elevated',
  },
  fs: {
    key: 'fs',
    label: '磁盘读写',
    description: '读取或写入计算机上的任意文本文件与目录列表',
    risk: 'high',
  },
  shell: {
    key: 'shell',
    label: '执行命令',
    description: '启动本地程序、运行命令行工具或用系统默认方式打开目标',
    risk: 'high',
  },
}

export function describePluginPermission(perm: string): PluginPermissionMeta {
  const known = PLUGIN_PERMISSION_META[perm]
  if (known) return known
  return {
    key: perm,
    label: perm,
    description: `未登记的扩展权限（${perm}）`,
    risk: 'elevated',
  }
}
