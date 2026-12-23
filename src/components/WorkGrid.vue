<script setup lang="ts">
import { computed } from 'vue'
import type { WorkItem } from '../api'
import { useAppStore } from '../store'
import WorkCard from './WorkCard.vue'

const props = withDefaults(
  defineProps<{
    works: WorkItem[]
    source: string
    loading?: boolean
    skeletonCount?: number
    showSite?: boolean
    progressMap?: Record<string, number>
    showRank?: boolean
    rankOffset?: number
  }>(),
  { loading: false, skeletonCount: 12, showSite: false, progressMap: undefined, showRank: false, rankOffset: 0 },
)

const store = useAppStore()

const cardMin = computed(() => {
  const value = Number(store.settings.gridColumns ?? 0)
  const map: Record<number, number> = { 0: 176, 2: 300, 3: 236, 4: 192, 5: 162, 6: 138 }
  return map[value] ?? 176
})

const skeletonItems = computed(() => Array.from({ length: props.skeletonCount }, (_, i) => i))

function sourceFor(work: WorkItem): string {
  return work.source || props.source
}
</script>

<template>
  <div class="work-grid-wrap" :style="{ '--card-min': `${cardMin}px` }">
    <div v-if="loading && works.length === 0" class="work-grid">
      <div v-for="n in skeletonItems" :key="n" class="sk-card">
        <div class="skeleton sk-cover" />
        <div class="skeleton sk-line" />
        <div class="skeleton sk-line short" />
      </div>
    </div>
    <div v-else class="work-grid" :class="{ refreshing: loading }">
      <WorkCard
        v-for="(work, index) in works"
        :key="`${sourceFor(work)}:${work.id || index}:${index}`"
        :work="work"
        :source="sourceFor(work)"
        :show-site="showSite"
        :progress="progressMap?.[work.id] ?? 0"
        :rank="showRank ? rankOffset + index + 1 : 0"
        :eager="index < 6"
      />
    </div>
  </div>
</template>

<style scoped>
.work-grid-wrap {
  width: 100%;
}
.work-grid.refreshing {
  opacity: 0.55;
  pointer-events: none;
  transition: opacity 0.2s;
}
</style>
