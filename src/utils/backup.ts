const BACKUP_REASON_MAP: Record<string, string> = {
  manual: '手动备份',
  auto: '自动备份',
  'workspace-change': '空间变更备份',
  init: '初始化备份',
  'before-restore': '恢复前备份',
  'post-restore': '恢复后备份',
  'recovery-reset': '异常重置备份',
  'manual-export': '手动导出备份',
  'manual-import': '导入恢复备份',
}

export function formatBackupReason(reason: string): string {
  return BACKUP_REASON_MAP[reason] ?? reason
}
