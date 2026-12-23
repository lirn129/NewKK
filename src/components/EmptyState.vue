<script setup lang="ts">
import type { Component } from 'vue'

defineProps<{
  icon?: Component
  title: string
  desc?: string
}>()
</script>

<template>
  <div class="empty">
    <div v-if="icon" class="empty-icon"><component :is="icon" /></div>
    <div class="empty-title">{{ title }}</div>
    <div v-if="desc" class="empty-desc">{{ desc }}</div>
    <div v-if="$slots.default" class="mt-12"><slot /></div>
  </div>
</template>
