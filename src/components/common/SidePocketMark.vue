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
    viewBox="0 0 28 28"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    class="shrink-0"
  >
    <defs>
      <linearGradient id="sp_bg_grad" x1="3" y1="2" x2="25" y2="26" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#6E94FF" />
        <stop offset="55%" stop-color="#4B72F5" />
        <stop offset="100%" stop-color="#3B82F6" />
      </linearGradient>
      <linearGradient id="sp_card_top" x1="8" y1="6" x2="20" y2="14" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.65" />
        <stop offset="100%" stop-color="#DCE8FF" stop-opacity="0.32" />
      </linearGradient>
      <linearGradient id="sp_pocket_front" x1="14" y1="10.5" x2="14" y2="22.5" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.96" />
        <stop offset="100%" stop-color="#E7EEFF" stop-opacity="0.88" />
      </linearGradient>
    </defs>

    <!-- 柔和 Squircle 底板 -->
    <rect x="2" y="2" width="24" height="24" rx="7.2" fill="url(#sp_bg_grad)" />
    <!-- 顶部微弱高光 -->
    <rect
      x="2.5"
      y="2.5"
      width="23"
      height="23"
      rx="6.7"
      stroke="white"
      stroke-opacity="0.24"
      stroke-width="1"
    />

    <!-- 后层收纳卡片轮廓 -->
    <rect x="7.8" y="6.2" width="12.4" height="8" rx="2.4" fill="url(#sp_card_top)" />

    <!-- 前层温柔圆弧口袋 -->
    <path
      d="M6.4 11.4C6.4 10.3507 7.25066 9.5 8.3 9.5H10.7C11.15 9.5 11.55 9.75 11.82 10.12C12.26 10.72 13.06 11.1 14 11.1C14.94 11.1 15.74 10.72 16.18 10.12C16.45 9.75 16.85 9.5 17.3 9.5H19.7C20.7493 9.5 21.6 10.3507 21.6 11.4V16.6C21.6 19.6928 19.0928 22.2 16 22.2H12C8.90721 22.2 6.4 19.6928 6.4 16.6V11.4Z"
      fill="url(#sp_pocket_front)"
    />

    <!-- 口袋中央极简指示条 -->
    <rect x="11.4" y="14.7" width="5.2" height="1.5" rx="0.75" fill="#4B72F5" fill-opacity="0.55" />
  </svg>
</template>
