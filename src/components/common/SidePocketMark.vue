<script setup lang="ts">
import { useId } from 'vue'

withDefaults(
  defineProps<{
    size?: number
  }>(),
  {
    size: 18,
  },
)

const uid = useId().replace(/:/g, '_')
const bgId = `sp_bg_${uid}`
const rimId = `sp_rim_${uid}`
const capId = `sp_cap_${uid}`
const backId = `sp_back_${uid}`
const frontId = `sp_front_${uid}`
</script>

<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 256 256"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    class="shrink-0"
  >
    <defs>
      <linearGradient :id="bgId" x1="22" y1="16" x2="234" y2="242" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#5584FF" />
        <stop offset="52%" stop-color="#345EF5" />
        <stop offset="100%" stop-color="#1E40C8" />
      </linearGradient>
      <linearGradient :id="rimId" x1="128" y1="12" x2="128" y2="160" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.38" />
        <stop offset="100%" stop-color="#FFFFFF" stop-opacity="0.04" />
      </linearGradient>
      <linearGradient :id="capId" x1="204" y1="76" x2="204" y2="180" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.96" />
        <stop offset="100%" stop-color="#B9D0FF" stop-opacity="0.72" />
      </linearGradient>
      <linearGradient :id="backId" x1="56" y1="50" x2="172" y2="128" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.56" />
        <stop offset="100%" stop-color="#D7E4FF" stop-opacity="0.26" />
      </linearGradient>
      <linearGradient :id="frontId" x1="113" y1="88" x2="113" y2="204" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#FFFFFF" />
        <stop offset="100%" stop-color="#EDF2FF" />
      </linearGradient>
    </defs>

    <rect x="12" y="12" width="232" height="232" rx="58" :fill="`url(#${bgId})`" />
    <rect x="14" y="14" width="228" height="228" rx="56" :stroke="`url(#${rimId})`" stroke-width="4" />

    <rect x="196" y="76" width="16" height="104" rx="8" :fill="`url(#${capId})`" />

    <rect x="56" y="50" width="116" height="78" rx="20" :fill="`url(#${backId})`" />
    <rect x="57.5" y="51.5" width="113" height="75" rx="18.5" stroke="#FFFFFF" stroke-opacity="0.30" stroke-width="3" />

    <path
      d="M42 106C42 96.0589 50.0589 88 60 88H83C87.2 88 91.05 90.35 93.6 93.8C97.7 99.4 104.7 103 113 103C121.3 103 128.3 99.4 132.4 93.8C134.95 90.35 138.8 88 143 88H166C175.941 88 184 96.0589 184 106V154C184 181.614 161.614 204 134 204H92C64.3858 204 42 181.614 42 154V106Z"
      :fill="`url(#${frontId})`"
    />

    <rect x="89" y="144" width="48" height="12" rx="6" fill="#345EF5" />
  </svg>
</template>
