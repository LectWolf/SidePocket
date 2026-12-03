<script setup lang="ts">
import { computed, ref } from 'vue'
import { AlertTriangle, RotateCcw, ShieldAlert } from 'lucide-vue-next'
import SpButton from './SpButton.vue'
import SpModal from './SpModal.vue'
import { formatBackupReason } from '@/utils/backup'
import type { RecoveryReport } from '@/types/app'

const props = defineProps<{
  report: RecoveryReport
  busy?: boolean
}>()

const emit = defineEmits<{
  restore: [string]
  dismiss: []
}>()

const selectedBackupId = ref<string>('')

const validBackups = computed(() => props.report.availableBackups.filter((b) => b.valid))

const activeBackupId = computed(() => {
  if (selectedBackupId.value) return selectedBackupId.value
  return validBackups.value[0]?.id ?? ''
})

function formatTime(ms: number) {
  return new Date(ms).toLocaleString('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}
</script>

<template>
  <SpModal
    :visible="report.hasIssues"
    title="需要恢复配置"
    description="为避免布局数据丢失，系统已保留原有文件现场，你可以从历史备份恢复："
    width-class="max-w-[440px]"
    @close="emit('dismiss')"
  >
    <div class="space-y-3">
      <div class="space-y-1.5 rounded-[var(--sp-radius-control)] border border-[var(--sp-danger-soft)] bg-[var(--sp-danger-soft)] p-3">
        <div
          v-for="issue in report.issues"
          :key="issue.fileName + issue.reason"
          class="flex items-start gap-2 text-xs text-[var(--sp-text-primary)]"
        >
          <ShieldAlert class="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--sp-danger)]" />
          <div class="min-w-0">
            <span class="font-semibold">{{ issue.fileName }}</span>
            <span class="mx-1 text-[var(--sp-text-muted)]">·</span>
            <span class="text-[var(--sp-text-secondary)]">{{ issue.reason }}</span>
          </div>
        </div>
      </div>

      <div v-if="validBackups.length > 0" class="space-y-1.5">
        <div class="text-xs font-medium text-[var(--sp-text-secondary)]">
          可用历史备份（最近 {{ validBackups.length }} 份）：
        </div>
        <div class="max-h-36 space-y-1 overflow-y-auto pr-1">
          <button
            v-for="b in validBackups"
            :key="b.id"
            type="button"
            class="flex w-full items-center justify-between rounded-[var(--sp-radius-control)] border px-2.5 py-2 text-left text-xs transition-colors cursor-pointer"
            :class="
              activeBackupId === b.id
                ? 'border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] text-[var(--sp-text-primary)]'
                : 'border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] text-[var(--sp-text-secondary)] hover:bg-[var(--sp-surface-subtle-hover)]'
            "
            @click="selectedBackupId = b.id"
          >
            <span class="font-medium">{{ formatTime(b.createdAtMs) }}</span>
            <span class="text-[11px] text-[var(--sp-text-muted)]">
              {{ b.cardCount }} 张卡片 · {{ formatBackupReason(b.reason) }}
            </span>
          </button>
        </div>
      </div>

      <div
        v-else
        class="flex items-center gap-2 rounded-[var(--sp-radius-control)] bg-[var(--sp-warning-soft)] p-3 text-xs text-[var(--sp-warning)]"
      >
        <AlertTriangle class="h-4 w-4 shrink-0" />
        <span>未找到可恢复的历史快照，可选择使用默认配置重建。</span>
      </div>
    </div>

    <template #footer>
      <SpButton variant="ghost" :disabled="busy" @click="emit('dismiss')">
        使用当前默认配置
      </SpButton>
      <SpButton
        v-if="validBackups.length > 0"
        variant="primary"
        :disabled="busy || !activeBackupId"
        @click="emit('restore', activeBackupId)"
      >
        <RotateCcw class="h-3.5 w-3.5" />
        <span>恢复所选存档</span>
      </SpButton>
    </template>
  </SpModal>
</template>
