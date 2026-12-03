<script setup lang="ts">
import { onBeforeUnmount, onMounted } from 'vue'
import { X } from 'lucide-vue-next'

const props = withDefaults(
  defineProps<{
    visible: boolean
    title: string
    description?: string
    widthClass?: string
  }>(),
  {
    description: '',
    widthClass: 'max-w-[380px]',
  },
)

const emit = defineEmits<{
  close: []
}>()

function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && props.visible) {
    emit('close')
  }
}

onMounted(() => window.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
</script>

<template>
  <Teleport to="body">
    <Transition
      enter-active-class="transition duration-150 ease-out"
      enter-from-class="opacity-0"
      enter-to-class="opacity-100"
      leave-active-class="transition duration-120 ease-in"
      leave-from-class="opacity-100"
      leave-to-class="opacity-0"
    >
      <div
        v-if="visible"
        class="fixed inset-0 z-[90] flex items-center justify-center bg-black/45 p-4 backdrop-blur-[3px]"
        @pointerdown.self="emit('close')"
      >
        <div
          role="dialog"
          aria-modal="true"
          :class="widthClass"
          class="sp-popover-surface w-full overflow-hidden rounded-[14px] p-5"
        >
          <div class="flex items-start justify-between gap-3">
            <div>
              <h3 class="text-[15px] font-semibold text-[var(--sp-text-primary)]">
                {{ title }}
              </h3>
              <p
                v-if="description"
                class="mt-1 text-xs leading-relaxed text-[var(--sp-text-secondary)]"
              >
                {{ description }}
              </p>
            </div>
            <button
              type="button"
              aria-label="关闭弹窗"
              class="flex h-6 w-6 items-center justify-center rounded-lg text-[var(--sp-text-muted)] hover:bg-[var(--sp-surface-subtle-hover)] hover:text-[var(--sp-text-primary)] cursor-pointer"
              @click="emit('close')"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </div>

          <div class="mt-3">
            <slot />
          </div>

          <div v-if="$slots.footer" class="mt-5 flex flex-wrap items-center justify-end gap-2">
            <slot name="footer" />
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
