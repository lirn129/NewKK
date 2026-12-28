<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onDeactivated, onMounted, reactive, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  ArrowRight,
  BookOpen,
  Clock3,
  Compass,
  Flame,
  Heart,
  Layers,
  RefreshCw,
  Search,
  Sparkles,
  Star,
  TrendingUp,
} from 'lucide-vue-next'
import { api, coverFallback, type SavedWork, type SiteInfo, type WorkItem } from '../api'
import AsyncImage from '../components/AsyncImage.vue'
import CategoryIcon from '../components/CategoryIcon.vue'
import EmptyState from '../components/EmptyState.vue'
import SectionHeader from '../components/SectionHeader.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import WorkCard from '../components/WorkCard.vue'
import WorkGrid from '../components/WorkGrid.vue'
import { useAppStore } from '../store'
import { categoryColor, categoryLabel, defaultOptionsFor, formatCount, hexToRgba, languageLabel, mediaKindOf, workPageItems } from '../utils'

interface ShelfState {
  loading: boolean
  error: string
  items: WorkItem[]
  page: number
  feedKey: string
  hasNext: boolean
}

const store = useAppStore()
const router = useRouter()

const preferredOrder = [
  'ehentai', 'nhentai', 'wnacg', 'jm', 'eporner', 'pornhub', 'xvideos', 'hanime1',
  'feed51cg', 'redgifs', 'iwara', 'hentaihaven', 'asmrhoney', 'danbooru', 'gelbooru',
  'xiuren', 'nudecosplay', 'hentaiasmr', 'asmrmoon', 'jable', 'supjav', 'hanime',
  'feedheiliao', 'feedmrds', 'drama91', 'pixiv', 'yandere', 'cosplaytele', 'book18',
  'cool18', 'itchio', 'gamcore', 'xhamster', 'missav', 'av123', 'spankbang',
]

const categories = [
  { key: 'all', label: '全部', icon: Sparkles },
  { key: 'doujin', label: '本子' },
  { key: 'anime', label: '里番' },
  { key: 'jav', label: 'JAV' },
  { key: 'adult', label: '视频' },
  { key: 'gallery', label: '写真' },
  { key: 'illustration', label: '美图' },
  { key: 'shortvideo', label: '短视频' },
  { key: 'asmr', label: '音声' },
  { key: 'novel', label: '小说' },
  { key: 'game', label: '游戏' },
  { key: 'feed', label: '吃瓜' },
]

const categoryFilter = ref('all')
const visibleCount = ref(8)
const showAllSites = ref(false)
const shelves = reactive<Record<string, ShelfState>>({})
const library = ref<SavedWork[]>([])
const heroIndex = ref(0)
const heroPaused = ref(false)
const refreshing = ref(false)
let heroTimer: number | undefined

function priorityOf(site: SiteInfo) {
  const index = preferredOrder.indexOf(site.key)
  return index === -1 ? 999 : index
}

const feedSites = computed(() => {
  const list = store.enabledSites.filter(
    (s) => s.feed && s.entryFeed?.key && !s.reverseOnly && !s.rankingOnly && !s.metadata,
  )
  return [...list].sort((a, b) => priorityOf(a) - priorityOf(b))
})

const filteredSites = computed(() => {
  if (categoryFilter.value === 'all') return feedSites.value
  return feedSites.value.filter((s) => s.category === categoryFilter.value)
})

const visibleSites = computed(() => filteredSites.value.slice(0, visibleCount.value))
const remainingSites = computed(() => filteredSites.value.slice(visibleCount.value))

const continueItems = computed(() => {
  return library.value
    .filter((w) => w.historyMs && w.summary)
    .slice(0, 12)
    .map((w) => ({
      saved: w,
      work: { ...(w.summary as WorkItem), id: w.id, title: w.title || w.summary?.title || '' } as WorkItem,
    }))
})

const heroItems = computed(() => {
  const items: { work: WorkItem; site: SiteInfo; source: string }[] = []
  for (const site of visibleSites.value) {
    const shelf = shelves[site.key]
    if (!shelf || shelf.loading && shelf.items.length === 0) continue
    for (const work of shelf.items.slice(0, 3)) {
      if (work.cover && work.title) items.push({ work, site, source: site.key })
      if (items.length >= 6) return items
    }
  }
  return items
})

const currentHero = computed(() => heroItems.value[heroIndex.value % Math.max(1, heroItems.value.length)] ?? null)

interface ShelfJob {
  siteKey: string
  feedKey: string
  state: ShelfState
}

// The shared runtime keeps at most four warm QuickJS engines (out of six leases).
// Limiting concurrent shelf loads avoids starving later requests while still
// filling the page progressively.
const SHELF_CONCURRENCY = 4
let shelfActive = 0
let shelfRequestSeq = 0
const shelfQueue: ShelfJob[] = []
const activeShelfRequests = new Map<string, string>()

function cancelShelfRequests(keep?: Set<string>) {
  for (const [siteKey, requestId] of [...activeShelfRequests]) {
    if (keep?.has(siteKey)) continue
    activeShelfRequests.delete(siteKey)
    void api.cancelRequest(requestId).catch(() => undefined)
    const state = shelves[siteKey]
    if (state && state.loading && state.items.length === 0) {
      state.loading = false
      state.error = ''
    }
  }
  if (!keep) {
    shelfQueue.length = 0
    return
  }
  for (let index = shelfQueue.length - 1; index >= 0; index--) {
    const job = shelfQueue[index]!
    if (!keep.has(job.siteKey)) shelfQueue.splice(index, 1)
  }
}

function pumpShelfQueue() {
  while (shelfActive < SHELF_CONCURRENCY && shelfQueue.length > 0) {
    const job = shelfQueue.shift()!
    if (shelves[job.siteKey] !== job.state || !job.state.loading) continue
    shelfActive++
    const site = store.siteMap.get(job.siteKey)
    const options = defaultOptionsFor((site?.entryFeed as any)?.options)
    const requestId = `shelf:${job.siteKey}:${++shelfRequestSeq}`
    activeShelfRequests.set(job.siteKey, requestId)
    api
      .browse<{ items?: WorkItem[]; sections?: { title: string; items: WorkItem[] }[]; hasNext?: boolean }>(
        job.siteKey,
        'feed',
        [job.feedKey, { page: 1, cursor: null, options, common: {} }],
        requestId,
      )
      .then((page) => {
        if (shelves[job.siteKey] !== job.state) return
        job.state.items = workPageItems(page).slice(0, 14)
        job.state.page = 1
        job.state.hasNext = !!page.hasNext
        job.state.loading = false
      })
      .catch((error) => {
        if (shelves[job.siteKey] !== job.state) return
        job.state.loading = false
        if (error?.code === 'cancelled') return
        job.state.error = error?.message ?? '加载失败'
      })
      .finally(() => {
        if (activeShelfRequests.get(job.siteKey) === requestId) activeShelfRequests.delete(job.siteKey)
        shelfActive--
        pumpShelfQueue()
      })
  }
}

function ensureShelf(site: SiteInfo, force = false) {
  const feedKey = site.entryFeed?.key
  if (!feedKey) return
  const existing = shelves[site.key]
  if (!force && (existing?.loading || existing?.items?.length || existing?.error)) return
  if (!existing || force) {
    shelves[site.key] = { loading: true, error: '', items: [], page: 0, feedKey, hasNext: false }
  }
  const state = shelves[site.key]!
  state.loading = true
  shelfQueue.push({ siteKey: site.key, feedKey, state })
  pumpShelfQueue()
}

function loadVisible(force = false) {
  for (const site of visibleSites.value) {
    if (force) delete shelves[site.key]
    ensureShelf(site)
  }
}

async function reloadAll() {
  refreshing.value = true
  cancelShelfRequests()
  for (const site of visibleSites.value) delete shelves[site.key]
  loadVisible(true)
  await loadLibrary()
  window.setTimeout(() => (refreshing.value = false), 600)
}

async function loadLibrary() {
  try {
    library.value = await api.continueWorks(12)
  } catch {
    library.value = []
  }
}

function goSite(site: SiteInfo) {
  router.push({ name: 'site', params: { key: site.key } })
}

function goWork(source: string, work: WorkItem) {
  store.rememberPreview(source, work)
  router.push({ name: 'work', params: { source, id: work.id } })
}

function setHero(index: number) {
  heroIndex.value = index
  restartHeroTimer()
}

function restartHeroTimer() {
  if (heroTimer) window.clearInterval(heroTimer)
  heroTimer = window.setInterval(() => {
    if (heroPaused.value || heroItems.value.length < 2) return
    heroIndex.value = (heroIndex.value + 1) % heroItems.value.length
  }, 7000)
}

function shelfRetry(site: SiteInfo) {
  delete shelves[site.key]
  ensureShelf(site)
}

watch(
  () => [filteredSites.value.map((s) => s.key).join(','), visibleCount.value] as const,
  () => {
    heroIndex.value = 0
    cancelShelfRequests(new Set(visibleSites.value.map((site) => site.key)))
    loadVisible()
  },
)

watch(
  () => heroItems.value.length,
  () => {
    if (heroIndex.value >= heroItems.value.length) heroIndex.value = 0
  },
)

let loadedOnce = false

onMounted(async () => {
  loadVisible()
  await loadLibrary()
  restartHeroTimer()
  loadedOnce = true
})

onActivated(() => {
  // Shelves stay exactly as they were; only unfinished shelves and the
  // "continue watching" shelf refresh.
  if (loadedOnce) {
    loadVisible()
    void loadLibrary()
  }
})

onDeactivated(() => {
  // Do not keep consuming plugin leases while the user browses another page.
  cancelShelfRequests()
})

onBeforeUnmount(() => {
  cancelShelfRequests()
  if (heroTimer) window.clearInterval(heroTimer)
})

const heroStyle = computed(() => {
  const hero = currentHero.value
  if (!hero) return {}
  const color = hero.site.color || '#8b7bff'
  return {
    '--hero-color': color,
    background: `linear-gradient(120deg, ${hexToRgba(color, 0.32)} 0%, rgba(10, 11, 18, 0.72) 48%, rgba(8, 9, 15, 0.92) 100%)`,
  }
})
</script>

<template>
  <div class="page discover-page">
    <!-- Hero -->
    <section v-if="currentHero" class="hero" :style="heroStyle" @mouseenter="heroPaused = true" @mouseleave="heroPaused = false">
      <div class="hero-bg">
        <AsyncImage :source="currentHero.source" :url="coverFallback(currentHero.work)" :alt="currentHero.work.title" eager />
      </div>
      <div class="hero-overlay" />
      <div class="hero-content">
        <div class="hero-top">
          <span class="hero-eyebrow"><Flame /> 今日精选</span>
          <div class="hero-site" @click="goSite(currentHero.site)">
            <SiteAvatar :name="currentHero.site.name" :color="currentHero.site.color" size="sm" :site-key="currentHero.site.key" />
            <span>{{ currentHero.site.name }}</span>
            <ArrowRight />
          </div>
        </div>
        <h1 class="hero-title line-clamp-2">{{ currentHero.work.title }}</h1>
        <p v-if="currentHero.work.subtitle" class="hero-sub line-clamp-2">{{ currentHero.work.subtitle }}</p>
        <div class="hero-meta">
          <span class="hero-pill" :style="{ background: hexToRgba(categoryColor(currentHero.work.category || currentHero.site.category), 0.28), color: '#fff' }">
            {{ categoryLabel(currentHero.work.category || currentHero.site.category) }}
          </span>
          <span v-if="currentHero.work.authors?.length" class="hero-meta-item">{{ currentHero.work.authors.slice(0, 3).join(' / ') }}</span>
          <span v-if="currentHero.work.pages" class="hero-meta-item">{{ currentHero.work.pages }} 页</span>
          <span v-if="currentHero.work.rating" class="hero-meta-item"><Star style="fill: #fbbf24; color: #fbbf24" /> {{ currentHero.work.rating }}</span>
          <span v-if="currentHero.work.language" class="hero-meta-item">{{ languageLabel(currentHero.work.language) }}</span>
          <span v-if="currentHero.work.views" class="hero-meta-item">{{ formatCount(currentHero.work.views) }} 浏览</span>
        </div>
        <div class="hero-actions">
          <button class="btn btn-primary btn-lg" @click="goWork(currentHero.source, currentHero.work)">
            <BookOpen /> 立即查看
          </button>
          <button class="btn btn-outline btn-lg hero-soft-btn" @click="store.quickToggleFavorite(currentHero.source, currentHero.work)">
            <Heart :style="store.isFavorite(currentHero.source, currentHero.work.id) ? 'fill:#ff6b81;color:#ff6b81' : ''" />
            {{ store.isFavorite(currentHero.source, currentHero.work.id) ? '已收藏' : '收藏' }}
          </button>
        </div>
      </div>

      <div v-if="heroItems.length > 1" class="hero-side">
        <button
          v-for="(item, index) in heroItems.slice(0, 4)"
          :key="`${item.source}:${item.work.id}`"
          class="hero-thumb"
          :class="{ active: index === heroIndex % heroItems.length }"
          @click="setHero(index)"
        >
          <div class="hero-thumb-img">
            <AsyncImage :source="item.source" :url="coverFallback(item.work)" :alt="item.work.title" />
          </div>
          <div class="hero-thumb-text">
            <span class="t line-clamp-2">{{ item.work.title }}</span>
            <span class="s">{{ item.site.name }}</span>
          </div>
        </button>
      </div>
    </section>

    <!-- Fallback welcome banner -->
    <section v-else class="welcome-hero">
      <div class="wh-glow" />
      <div class="wh-content">
        <span class="hero-eyebrow"><Sparkles /> NewKK · Vue Desktop</span>
        <h1 class="display-title">发现你想看的<span class="text-gradient">一切</span></h1>
        <p>聚合 100+ 站点插件，跨站搜索、沉浸阅读、高清播放与本地书库，一站式完成。</p>
        <div class="row gap-12 wrap mt-24">
          <button class="btn btn-primary btn-lg" @click="router.push('/search')"><Search /> 开始搜索</button>
          <button class="btn btn-outline btn-lg hero-soft-btn" @click="router.push('/sites')"><Layers /> 管理站点</button>
        </div>
      </div>
    </section>

    <!-- Continue reading / watching -->
    <template v-if="continueItems.length > 0">
      <SectionHeader title="继续观看" subtitle="接着上次的进度继续" action-text="全部历史" @action="router.push('/history')">
        <template #icon><Clock3 /></template>
      </SectionHeader>
      <div class="continue-row">
        <div
          v-for="item in continueItems"
          :key="`${item.saved.source}:${item.saved.id}`"
          class="continue-card card card-hover"
          @click="goWork(item.saved.source, item.work)"
        >
          <div class="continue-cover">
            <AsyncImage v-if="coverFallback(item.work)" :source="item.saved.source" :url="coverFallback(item.work)" :alt="item.work.title" />
            <div v-else class="work-cover-fallback" :style="{ background: hexToRgba(store.siteMap.get(item.saved.source)?.color, 0.4) }">
              <CategoryIcon :kind="item.saved.media || item.saved.itemKind || ''" :category="store.siteMap.get(item.saved.source)?.category" />
            </div>
            <div class="continue-progress"><span :style="{ width: `${Math.max(4, item.saved.fraction * 100)}%` }" /></div>
            <span class="badge continue-badge">
              {{ item.saved.media === 'video' ? '视频' : item.saved.media === 'novel' ? '小说' : '阅读' }}
              {{ Math.round(item.saved.fraction * 100) }}%
            </span>
          </div>
          <div class="continue-info">
            <div class="ws-name">
              <SiteAvatar :name="store.siteMap.get(item.saved.source)?.name" :color="store.siteMap.get(item.saved.source)?.color" size="sm" />
              <span class="ellipsis">{{ store.siteMap.get(item.saved.source)?.name ?? item.saved.source }}</span>
            </div>
            <div class="continue-title line-clamp-2">{{ item.work.title }}</div>
            <div class="continue-chapter ellipsis">{{ item.saved.historyChapter || '上次观看' }} · {{ item.saved.historyPageCount ? `${item.saved.historyPage + 1}/${item.saved.historyPageCount} 页` : '' }}</div>
          </div>
        </div>
      </div>
    </template>

    <!-- Category chips -->
    <div class="discover-toolbar">
      <div class="chips">
        <button
          v-for="cat in categories"
          :key="cat.key"
          class="chip"
          :class="{ active: categoryFilter === cat.key }"
          @click="categoryFilter = cat.key; visibleCount = 8"
        >
          {{ cat.label }}
        </button>
      </div>
      <button class="btn btn-ghost btn-sm" :disabled="refreshing" @click="reloadAll">
        <RefreshCw :class="{ spinning: refreshing }" /> 刷新
      </button>
    </div>

    <!-- Site shelves -->
    <template v-if="visibleSites.length > 0">
      <section v-for="site in visibleSites" :key="site.key" class="shelf-section">
        <SectionHeader
          :title="site.name || site.key"
          :subtitle="site.description || ''"
          action-text="进入站点"
          @action="goSite(site)"
        >
          <template #icon>
            <SiteAvatar :name="site.name" :color="site.color" size="sm" :site-key="site.key" />
          </template>
          <template #extra>
            <span class="badge badge-muted">{{ categoryLabel(site.category) }}</span>
            <span class="badge badge-muted">{{ site.entryFeed?.label || '推荐' }}</span>
          </template>
        </SectionHeader>

        <div v-if="shelves[site.key]?.loading && (shelves[site.key]?.items.length ?? 0) === 0" class="h-scroll">
          <div v-for="n in 9" :key="n" style="width: 168px">
            <div class="sk-card">
              <div class="skeleton sk-cover" />
              <div class="skeleton sk-line" />
              <div class="skeleton sk-line short" />
            </div>
          </div>
        </div>

        <div v-else-if="shelves[site.key]?.error" class="shelf-error card">
          <div class="row gap-8">
            <span class="badge badge-danger">加载失败</span>
            <span class="muted ellipsis">{{ shelves[site.key]?.error }}</span>
          </div>
          <div class="row gap-8">
            <button class="btn btn-outline btn-sm" @click="shelfRetry(site)"><RefreshCw /> 重试</button>
            <button class="btn btn-soft btn-sm" @click="goSite(site)">前往站点 <ArrowRight /></button>
          </div>
        </div>

        <div v-else-if="(shelves[site.key]?.items.length ?? 0) === 0" class="shelf-empty card">
          <span class="muted">这个入口暂时没有内容</span>
          <button class="btn btn-ghost btn-sm" @click="goSite(site)">浏览站点其他分类 <ArrowRight /></button>
        </div>

        <div v-else class="h-scroll">
          <WorkCard
            v-for="work in shelves[site.key]!.items"
            :key="work.id"
            :work="work"
            :source="site.key"
          />
        </div>
      </section>
    </template>

    <EmptyState
      v-else-if="feedSites.length > 0"
      :icon="Compass"
      title="该分类下暂无可用站点"
      desc="换一个分类看看，或前往站点管理启用更多站点插件。"
    >
      <button class="btn btn-primary" @click="categoryFilter = 'all'">查看全部站点</button>
    </EmptyState>

    <EmptyState
      v-else
      :icon="Layers"
      title="没有启用的站点插件"
      desc="前往「站点管理」启用站点，或先检查网络连接后刷新。"
    >
      <button class="btn btn-primary" @click="router.push('/sites')">前往站点管理</button>
    </EmptyState>

    <!-- More shelves -->
    <div v-if="remainingSites.length > 0 || (categoryFilter === 'all' && feedSites.length > 0)" class="more-sites">
      <button v-if="remainingSites.length > 0" class="btn btn-outline btn-lg more-btn" @click="visibleCount += 8">
        <Layers /> 展开更多站点（还有 {{ remainingSites.length }} 个）
      </button>
      <button v-else-if="visibleCount > 8" class="btn btn-ghost more-btn" @click="visibleCount = 8">收起站点</button>
    </div>

    <!-- All sites launcher -->
    <SectionHeader title="全部站点" subtitle="点击任意站点直接进入浏览" action-text="管理站点" @action="router.push('/sites')">
      <template #icon><Layers /></template>
      <template #extra>
        <button class="chip chip-sm" :class="{ active: showAllSites }" @click="showAllSites = !showAllSites">
          {{ showAllSites ? '收起' : '展开全部' }}
        </button>
      </template>
    </SectionHeader>
    <div class="site-launch-grid">
      <button
        v-for="site in showAllSites ? store.enabledSites : store.enabledSites.slice(0, 18)"
        :key="site.key"
        class="site-launch card card-hover"
        @click="site.rankingOnly || !site.feed ? router.push({ name: 'site', params: { key: site.key } }) : goSite(site)"
      >
        <SiteAvatar :name="site.name" :color="site.color" size="md" :site-key="site.key" />
        <div class="sl-text">
          <div class="sl-name ellipsis">{{ site.name || site.key }}</div>
          <div class="sl-desc ellipsis">{{ site.description || categoryLabel(site.category) }}</div>
        </div>
        <span class="sl-dot" :style="{ background: categoryColor(site.category) }" :title="categoryLabel(site.category)" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.discover-page {
  padding-top: 6px;
}

/* Hero */
.hero {
  position: relative;
  border-radius: 28px;
  overflow: hidden;
  min-height: 380px;
  display: flex;
  border: 1px solid var(--border);
  box-shadow: var(--shadow);
  isolation: isolate;
}
.hero-bg {
  position: absolute;
  inset: 0;
  z-index: 0;
}
.hero-bg :deep(.async-image img) {
  width: 100%;
  height: 100%;
  object-fit: cover;
  filter: blur(26px) saturate(1.3) brightness(0.62);
  transform: scale(1.25);
  opacity: 0.85;
}
.hero-overlay {
  position: absolute;
  inset: 0;
  z-index: 1;
  background: linear-gradient(to top, rgba(7, 8, 14, 0.92), rgba(7, 8, 14, 0.25) 70%);
}
.hero-content {
  position: relative;
  z-index: 2;
  flex: 1;
  min-width: 0;
  padding: 30px 34px 32px;
  display: flex;
  flex-direction: column;
  justify-content: flex-end;
  color: #f4f5fb;
  max-width: 760px;
}
.hero-top {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: auto;
  flex-wrap: wrap;
}
.hero-eyebrow {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 11px;
  border-radius: 99px;
  background: rgba(255, 255, 255, 0.1);
  border: 1px solid rgba(255, 255, 255, 0.14);
  backdrop-filter: blur(12px);
  font-size: 11.5px;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: #fff;
}
.hero-eyebrow svg {
  width: 13px;
  height: 13px;
  color: #ffb199;
}
.hero-site {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  height: 30px;
  padding: 0 11px 0 5px;
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.1);
  backdrop-filter: blur(12px);
  border: 1px solid rgba(255, 255, 255, 0.12);
  font-size: 12px;
  font-weight: 650;
  color: #fff;
  cursor: pointer;
  transition: background 0.2s;
}
.hero-site:hover {
  background: rgba(255, 255, 255, 0.2);
}
.hero-site svg {
  width: 12px;
  height: 12px;
  opacity: 0.7;
}
.hero-title {
  font-size: clamp(26px, 3.1vw, 42px);
  font-weight: 800;
  letter-spacing: -0.035em;
  line-height: 1.14;
  margin-top: 18px;
  color: #fff;
  text-shadow: 0 4px 30px rgba(0, 0, 0, 0.45);
}
.hero-sub {
  margin-top: 10px;
  font-size: 13.5px;
  line-height: 1.65;
  color: rgba(244, 245, 251, 0.72);
  max-width: 620px;
}
.hero-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 14px;
  margin-top: 16px;
  font-size: 12.5px;
  color: rgba(244, 245, 251, 0.78);
}
.hero-pill {
  padding: 3px 10px;
  border-radius: 99px;
  font-weight: 700;
  font-size: 11.5px;
  border: 1px solid rgba(255, 255, 255, 0.14);
}
.hero-meta-item {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.hero-meta-item svg {
  width: 13px;
  height: 13px;
}
.hero-actions {
  display: flex;
  gap: 10px;
  margin-top: 22px;
  flex-wrap: wrap;
}
.hero-soft-btn {
  background: rgba(255, 255, 255, 0.1);
  border-color: rgba(255, 255, 255, 0.2);
  color: #fff;
  backdrop-filter: blur(10px);
}
.hero-soft-btn:hover {
  background: rgba(255, 255, 255, 0.2);
  border-color: rgba(255, 255, 255, 0.3);
}
.hero-side {
  position: relative;
  z-index: 2;
  width: 248px;
  flex-shrink: 0;
  padding: 22px 20px 22px 0;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 10px;
}
.hero-thumb {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px;
  border-radius: 14px;
  background: rgba(255, 255, 255, 0.07);
  border: 1px solid rgba(255, 255, 255, 0.08);
  backdrop-filter: blur(14px);
  text-align: left;
  transition: all 0.22s var(--ease);
  color: #fff;
}
.hero-thumb:hover {
  background: rgba(255, 255, 255, 0.14);
}
.hero-thumb.active {
  background: rgba(255, 255, 255, 0.16);
  border-color: rgba(255, 255, 255, 0.3);
  box-shadow: 0 10px 24px -12px rgba(0, 0, 0, 0.6);
}
.hero-thumb-img {
  width: 46px;
  height: 58px;
  border-radius: 9px;
  overflow: hidden;
  flex-shrink: 0;
  background: rgba(255, 255, 255, 0.1);
}
.hero-thumb-text {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.hero-thumb-text .t {
  font-size: 12px;
  font-weight: 650;
  line-height: 1.35;
}
.hero-thumb-text .s {
  font-size: 10.5px;
  color: rgba(255, 255, 255, 0.6);
}

/* Welcome fallback */
.welcome-hero {
  position: relative;
  overflow: hidden;
  border-radius: 28px;
  padding: 54px 44px;
  background: linear-gradient(135deg, rgba(139, 123, 255, 0.22), rgba(var(--accent-rgb), 0.12) 50%, rgba(56, 189, 248, 0.08));
  border: 1px solid var(--border);
  box-shadow: var(--shadow);
}
.wh-glow {
  position: absolute;
  width: 380px;
  height: 380px;
  right: -80px;
  top: -120px;
  border-radius: 50%;
  background: var(--accent);
  opacity: 0.25;
  filter: blur(80px);
}
.wh-content {
  position: relative;
  z-index: 2;
  max-width: 620px;
}
.wh-content .hero-eyebrow {
  background: var(--accent-soft);
  border-color: rgba(var(--accent-rgb), 0.2);
  color: var(--accent);
  margin-bottom: 16px;
}
.wh-content p {
  margin-top: 12px;
  color: var(--text-2);
  font-size: 14.5px;
  line-height: 1.75;
}

/* Continue row */
.continue-row {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
  gap: 14px;
}
.continue-card {
  display: flex;
  gap: 14px;
  padding: 12px;
  border-radius: 18px;
  cursor: pointer;
  align-items: center;
  min-width: 0;
}
.continue-cover {
  position: relative;
  width: 72px;
  height: 96px;
  border-radius: 12px;
  overflow: hidden;
  flex-shrink: 0;
  background: var(--surface-2);
}
.continue-progress {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 4px;
  background: rgba(0, 0, 0, 0.5);
}
.continue-progress > span {
  display: block;
  height: 100%;
  background: var(--accent-grad);
}
.continue-badge {
  position: absolute;
  top: 5px;
  left: 5px;
  height: 18px;
  font-size: 10px;
  padding: 0 6px;
}
.continue-info {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.ws-name {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  color: var(--text-3);
  font-weight: 600;
}
.continue-title {
  font-size: 13.5px;
  font-weight: 650;
  line-height: 1.4;
}
.continue-chapter {
  font-size: 11.5px;
  color: var(--text-3);
}

/* Toolbar */
.discover-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  margin-top: 30px;
  flex-wrap: wrap;
}
.discover-toolbar .chips {
  flex: 1;
}
.spinning {
  animation: spin 0.8s linear infinite;
}

.shelf-section {
  margin-top: 4px;
}
.shelf-error,
.shelf-empty {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 16px 18px;
  border-radius: 16px;
  flex-wrap: wrap;
}
.more-sites {
  display: flex;
  justify-content: center;
  margin-top: 26px;
}
.more-btn {
  min-width: 280px;
}
.site-launch-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
  gap: 12px;
}
.site-launch {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 12px;
  border-radius: 16px;
  text-align: left;
  min-width: 0;
}
.sl-text {
  flex: 1;
  min-width: 0;
}
.sl-name {
  font-size: 13.5px;
  font-weight: 650;
  color: var(--text);
}
.sl-desc {
  font-size: 11.5px;
  color: var(--text-3);
  margin-top: 2px;
}
.sl-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex-shrink: 0;
  opacity: 0.85;
}
@media (max-width: 1180px) {
  .hero-side {
    display: none;
  }
}
</style>
