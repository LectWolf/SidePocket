import { ref } from 'vue'

export interface ToastAction {
  label: string
  onClick: () => void | Promise<void>
}

export interface ToastItem {
  id: number
  message: string
  tone: 'info' | 'success' | 'warning' | 'danger'
  action?: ToastAction
}

const toasts = ref<ToastItem[]>([])
let nextId = 1

export function useToast() {
  function show(
    message: string,
    tone: ToastItem['tone'] = 'info',
    durationMs = 2400,
    action?: ToastAction,
  ) {
    const id = nextId++
    toasts.value.push({ id, message, tone, action })
    window.setTimeout(() => {
      dismiss(id)
    }, durationMs)
  }

  function dismiss(id: number) {
    toasts.value = toasts.value.filter((item) => item.id !== id)
  }

  return {
    toasts,
    show,
    dismiss,
  }
}
