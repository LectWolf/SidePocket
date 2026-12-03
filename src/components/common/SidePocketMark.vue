<script setup lang="ts">
withDefaults(
  defineProps<{
    size?: number
  }>(),
  {
    size: 18,
  },
)
</script>

<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    class="shrink-0"
  >
    <rect x="2" y="2" width="20" height="20" rx="6" fill="url(#sp_grad)" />
    <path
      d="M7 9.2C7 8.53726 7.53726 8 8.2 8H15.8C16.4627 8 17 8.53726 17 9.2V13.6C17 15.8091 15.2091 17.6 13 17.6H11C8.79086 17.6 7 15.8091 7 13.6V9.2Z"
      fill="white"
      fill-opacity="0.94"
    />
    <rect x="9.5" y="5.5" width="5" height="1.8" rx="0.9" fill="white" fill-opacity="0.72" />
    <defs>
      <linearGradient id="sp_grad" x1="2" y1="2" x2="22" y2="22" gradientUnits="userSpaceOnUse">
        <stop stop-color="#5E8BFF" />
        <stop offset="1" stop-color="#385BDB" />
      </linearGradient>
    </defs>
  </svg>
</template>
