<script setup lang="ts">
import { computed } from 'vue'
import { initialOf } from '../utils'

const props = withDefaults(
  defineProps<{
    name?: string
    color?: string
    size?: 'sm' | 'md' | 'lg' | 'xl'
    siteKey?: string
  }>(),
  { name: '', color: '#8b7bff', size: 'md', siteKey: '' },
)

const background = computed(() => {
  const color = props.color || '#8b7bff'
  return `linear-gradient(140deg, ${color} 0%, ${color} 46%, color-mix(in srgb, ${color} 62%, #0b0c12) 100%)`
})

const label = computed(() => initialOf(props.name || props.siteKey || '?'))
</script>

<template>
  <span class="site-avatar" :class="size" :style="{ background }" :title="name">
    {{ label }}
  </span>
</template>
