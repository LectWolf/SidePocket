<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { Keyboard } from 'lucide-vue-next'

const props = defineProps<{
  modelValue: string
}>()

const emit = defineEmits<{
  'update:modelValue': [string]
}>()

const recording = ref(false)

function normalizeKeyName(e: KeyboardEvent): string | null {
  const code = e.code
  if (
    code === 'ControlLeft' ||
    code === 'ControlRight' ||
    code === 'AltLeft' ||
    code === 'AltRight' ||
    code === 'ShiftLeft' ||
    code === 'ShiftRight' ||
    code === 'MetaLeft' ||
    code === 'MetaRight'
  ) {
    return null
  }
  if (code === 'Space') return 'Space'
  if (code.startsWith('Key') && code.length === 4) return code.slice(3)
  if (code.startsWith('Digit') && code.length === 6) return code.slice(5)
  if (/^F([1-9]|1[0-2])$/.test(code)) return code
  const map: Record<string, string> = {
    Backquote: 'Backquote',
    Minus: 'Minus',
    Equal: 'Equal',
    BracketLeft: 'BracketLeft',
    BracketRight: 'BracketRight',
    Backslash: 'Backslash',
    Semicolon: 'Semicolon',
    Quote: 'Quote',
    Comma: 'Comma',
    Period: 'Period',
    Slash: 'Slash',
    Tab: 'Tab',
    Enter: 'Enter',
    Backspace: 'Backspace',
  }
  return map[code] ?? null
}

function onKeydown(e: KeyboardEvent) {
  if (!recording.value) return
  e.preventDefault()
  e.stopPropagation()

  if (e.key === 'Escape') {
    recording.value = false
    return
  }

  const mainKey = normalizeKeyName(e)
  if (!mainKey) return

  const parts: string[] = []
  if (e.ctrlKey) parts.push('Ctrl')
  if (e.altKey) parts.push('Alt')
  if (e.shiftKey) parts.push('Shift')
  if (e.metaKey) parts.push('Super')

  if (parts.length === 0) return

  parts.push(mainKey)
  recording.value = false
  emit('update:modelValue', parts.join('+'))
}

function onBlur() {
  recording.value = false
}

onMounted(() => window.addEventListener('keydown', onKeydown, true))
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown, true))
</script>

<template>
  <button
    type="button"
    class="inline-flex h-8 min-w-[148px] items-center justify-center gap-2 rounded-[var(--sp-radius-control)] border px-3 text-xs font-medium transition-all cursor-pointer outline-none"
    :class="
      recording
        ? 'border-[var(--sp-accent)] bg-[var(--sp-accent-soft)] text-[var(--sp-accent-text)]'
        : 'border-[var(--sp-card-border)] bg-[var(--sp-surface-subtle)] text-[var(--sp-text-primary)] hover:bg-[var(--sp-surface-subtle-hover)]'
    "
    @click="recording = !recording"
    @blur="onBlur"
  >
    <Keyboard class="h-3.5 w-3.5 shrink-0 opacity-75" />
    <span>{{ recording ? '请按下组合键 (Esc取消)' : props.modelValue }}</span>
  </button>
</template>
