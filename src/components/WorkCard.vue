<script setup lang="ts">
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import { Bookmark, Heart, Images, Play, Star } from 'lucide-vue-next'
import type { WorkItem } from '../api'
import { useAppStore } from '../store'
import { categoryLabel, formatCount, formatDuration, hexToRgba, languageLabel, mediaKindOf } from '../utils'
import AsyncImage from './AsyncImage.vue'
import CategoryIcon from './CategoryIcon.vue'
import SiteAvatar from './SiteAvatar.vue'

const props = withDefaults(
  defineProps<{
    work: WorkItem
    source: string
    showSite?: boolean
    showFav?: boolean
    progress?: number
    rank?: number
    eager?: boolean
  }>(),
  { showSite: false, showFav: true, progress: 0, rank: 0, eager: false },
)

const router = useRouter()
const store = useAppStore()

const site = computed(() => store.siteMap.get(props.source))
const kind = computed(() => mediaKindOf(props.work, site.value?.type))
const color = computed(() => site.value?.color || '#8b7bff')
const cover = computed(() => {
  if (props.work.cover) return props.work.cover
  const first = props.work.coverImages?.find((entry) => typeof entry === 'string')
  return typeof first === 'string' ? first : ''
})
const favorited = computed(() => store.isFavorite(props.source, props.work.id))
const rating = computed(() => {
  const r = props.work.rating
  if (typeof r !== 'number' || !Number.isFinite(r) || r <= 0) return ''
  return r > 10 ? r.toFixed(0) : r.toFixed(1)
})
const subline = computed(() => {
  const parts: string[] = []
  if (props.work.authors?.length) parts.push(props.work.authors.slice(0, 2).join(' / '))
  else if (props.work.subtitle) parts.push(props.work.subtitle)
  else if (props.work.uploader) parts.push(props.work.uploader)
  const meta = props.work.pages ? `${props.work.pages}P` : formatDuration(props.work.duration)
  if (meta) parts.push(meta)
  else if (props.work.language) parts.push(languageLabel(props.work.language))
  return parts.join(' · ')
})

function open() {
  store.rememberPreview(props.source, { ...props.work, source: props.source } as any)
  router.push({ name: 'work', params: { source: props.source, id: props.work.id } })
}

async function toggleFav(event: Event) {
  event.stopPropagation()
  await store.quickToggleFavorite(props.source, props.work)
}

function actionLabel() {
  if (kind.value === 'video') return '播放'
  if (kind.value === 'novel') return '阅读'
  if (kind.value === 'article') return '查看'
  if (kind.value === 'voice' || kind.value === 'game' || kind.value === 'tavern') return '打开'
  return '阅读'
}

const coverStyle = computed(() => ({
  background: `linear-gradient(150deg, ${hexToRgba(color.value, 0.55)} 0%, ${hexToRgba(color.value, 0.18)} 45%, var(--surface-2) 100%)`,
}))
const coverAspect = computed(() => {
  if (props.work.voiceNodeType) return { aspectRatio: '1.05' }
  return undefined
})
</script>

<template>
  <article class="work-card" tabindex="0" @click="open" @keydown.enter="open">
    <div class="work-cover" :style="[coverStyle, coverAspect]">
      <AsyncImage v-if="cover" :source="source" :url="cover" :alt="work.title" :eager="eager" />
      <div v-else class="work-cover-fallback">
        <CategoryIcon :kind="kind" :category="work.category || site?.category" />
      </div>

      <div class="work-cover-top">
        <div class="row gap-6" style="min-width: 0">
          <span v-if="rank > 0" class="rank-pill" :class="{ top: rank <= 3 }">{{ rank }}</span>
          <span v-else-if="showSite && site" class="site-pill">
            <SiteAvatar :name="site.name" :color="site.color" size="sm" :site-key="site.key" />
            <span class="ellipsis">{{ site.name }}</span>
          </span>
          <span
            v-else-if="work.badge"
            class="badge"
            :style="work.badgeColor ? { background: work.badgeColor } : undefined"
          >
            {{ work.badge }}
          </span>
        </div>
        <button
          v-if="showFav"
          class="work-fav"
          :class="{ on: favorited }"
          :title="favorited ? '取消收藏' : '收藏'"
          @click="toggleFav"
        >
          <Heart />
        </button>
      </div>

      <div v-if="work.badge && ((showSite && site) || rank > 0)" class="work-badge-extra badge" :style="work.badgeColor ? { background: work.badgeColor } : undefined">
        {{ work.badge }}
      </div>

      <div class="work-cover-bottom">
        <span class="read-btn">
          <Play v-if="kind === 'video'" />
          <Bookmark v-else />
          {{ actionLabel() }}
        </span>
        <span class="work-meta-on-cover">
          <template v-if="rating">
            <Star style="fill: #fbbf24; color: #fbbf24" /> {{ rating }}
          </template>
          <template v-else-if="work.pages">{{ work.pages }} 页</template>
          <template v-else-if="work.views">{{ formatCount(work.views) }} 浏览</template>
        </span>
      </div>

      <div v-if="progress > 0" class="work-progress"><span :style="{ width: `${Math.min(100, progress * 100)}%` }" /></div>
    </div>

    <div class="work-title line-clamp-2">{{ work.title }}</div>
    <div class="work-sub">
      <span class="ellipsis">{{ subline || categoryLabel(work.category || site?.category) }}</span>
    </div>
  </article>
</template>

<style scoped>
.site-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  max-width: 128px;
  padding: 2px 8px 2px 3px;
  border-radius: 9px;
  background: rgba(10, 12, 20, 0.72);
  color: rgba(255, 255, 255, 0.92);
  font-size: 11px;
  font-weight: 650;
  /* Avoid a per-card backdrop blur: dozens of blurred layers are very costly while scrolling. */
  border: 1px solid rgba(255, 255, 255, 0.08);
}
.site-pill .site-avatar {
  box-shadow: none;
}
.rank-pill {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 30px;
  height: 30px;
  padding: 0 7px;
  border-radius: 10px;
  background: rgba(10, 12, 20, 0.76);
  color: #fff;
  font-size: 14px;
  font-weight: 800;
  font-style: italic;
  border: 1px solid rgba(255, 255, 255, 0.1);
}
.rank-pill.top {
  background: var(--accent-grad);
  border-color: transparent;
  box-shadow: 0 6px 16px -6px var(--accent-glow);
}
.work-badge-extra {
  position: absolute;
  left: 10px;
  top: 46px;
  z-index: 2;
}
</style>
