<script setup lang="ts">
import { computed } from 'vue'
import {
  BookOpen,
  BookText,
  Clapperboard,
  Film,
  Gamepad2,
  Globe,
  Headphones,
  Images,
  Mic,
  Newspaper,
  Play,
  Radio,
  Sparkles,
  Tv,
} from 'lucide-vue-next'

const props = defineProps<{ kind?: string | null; category?: string | null }>()

const icon = computed(() => {
  const kind = props.kind ?? ''
  const category = props.category ?? ''
  if (kind === 'video' || kind === 'anime' || kind === 'jav' || kind === 'adult' || kind === 'shortvideo' || kind === 'recording') {
    if (category === 'anime') return Clapperboard
    if (category === 'live') return Radio
    if (category === 'adult' || category === 'jav') return Film
    return Play
  }
  if (kind === 'voice' || category === 'asmr') return Headphones
  if (kind === 'novel') return BookText
  if (kind === 'game' || kind === 'onlineGame' || category === 'game' || category === 'onlineGame') return Gamepad2
  if (kind === 'tavern' || category === 'tavern') return Sparkles
  if (kind === 'article' || category === 'feed') return Newspaper
  if (category === 'gallery' || category === 'illustration') return Images
  if (category === 'live') return Tv
  if (category === 'asmr') return Mic
  if (kind === 'comic' || category === 'doujin') return BookOpen
  return Globe
})
</script>

<template>
  <component :is="icon" />
</template>
