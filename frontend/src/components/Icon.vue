<template>
  <svg class="icon" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
    <path v-if="name === 'sun'" stroke-linecap="round" stroke-linejoin="round" d="M12 4V2M12 22v-2M4 12H2M22 12h-2M5 5l-1.4-1.4M20.4 20.4 19 19M19 5l1.4-1.4M3.6 20.4 5 19M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z" />
    <path v-else-if="name === 'moon'" stroke-linecap="round" stroke-linejoin="round" d="M20 15.5A8.5 8.5 0 0 1 8.5 4 8.5 8.5 0 1 0 20 15.5Z" />
    <path v-else-if="name === 'search'" stroke-linecap="round" stroke-linejoin="round" d="m21 21-4.35-4.35M10.5 18a7.5 7.5 0 1 1 0-15 7.5 7.5 0 0 1 0 15Z" />
    <path v-else-if="name === 'arrow-left'" stroke-linecap="round" stroke-linejoin="round" d="M19 12H5m6-6-6 6 6 6" />
    <path v-else-if="name === 'folder'" stroke-linecap="round" stroke-linejoin="round" d="M3 7.5A2.5 2.5 0 0 1 5.5 5h4l2 2h7A2.5 2.5 0 0 1 21 9.5v7A2.5 2.5 0 0 1 18.5 19h-13A2.5 2.5 0 0 1 3 16.5v-9Z" />
    <path v-else-if="name === 'file'" stroke-linecap="round" stroke-linejoin="round" d="M7 3.5h7l4 4V19a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 6 19V5A1.5 1.5 0 0 1 7.5 3.5Zm6.5.5v4h4" />
    <path v-else-if="name === 'list'" stroke-linecap="round" stroke-linejoin="round" d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01" />
    <path v-else-if="name === 'check'" stroke-linecap="round" stroke-linejoin="round" d="m5 12.5 4.2 4.2L19 7" />
    <path v-else-if="name === 'chevron-down'" stroke-linecap="round" stroke-linejoin="round" d="m6 9 6 6 6-6" />
    <path v-else stroke-linecap="round" stroke-linejoin="round" d="M12 2.75 19.5 7v10L12 21.25 4.5 17V7L12 2.75Zm0 4.75v9M7.75 9.25l8.5 5M16.25 9.25l-8.5 5" />
  </svg>
</template>

<script setup lang="ts">
defineProps<{
  name: 'sun' | 'moon' | 'search' | 'arrow-left' | 'folder' | 'file' | 'list' | 'check' | 'chevron-down' | 'network'
}>()
</script>
