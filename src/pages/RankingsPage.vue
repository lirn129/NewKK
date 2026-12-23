<script setup lang="ts">
import { computed, onActivated, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  AlertTriangle,
  ChevronRight,
  ExternalLink,
  Loader2,
  RefreshCw,
  Search,
  Trophy,
} from 'lucide-vue-next'
import { api, openExternal, type RankingSpec, type SiteInfo, type SiteManifest } from '../api'
import AsyncImage from '../components/AsyncImage.vue'
import CategoryIcon from '../components/CategoryIcon.vue'
import EmptyState from '../components/EmptyState.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import { useAppStore } from '../store'
import { categoryColor, categoryLabel, formatCount, hexToRgba } from '../utils'

interface BoardRef {
  siteKey: string
  board: RankingSpec
}

interface RankingRow {
  id?: string
  rank?: number
  title?: string
  cover?: string
  keyword?: string
  url?: string
  subtitle?: string
  workId?: string
  kind?: string
  [key: string]: any
}

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const manifests = reactive<Record<string, SiteManifest | null>>({})
const loadingManifests = ref(true)
const section = ref<'all' | 'site' | 'market'>('all')
const activeKey = ref('')
const boardOptions = reactive<Record<string, any>>({})
const dynamicValues = reactive<Record<string, { value: any; label: string }[]>>({})

const rows = ref<RankingRow[]>([])
const loading = ref(false)
const loadingMore = ref(false)
const error = ref('')
const hasNext = ref(false)
const cursor = ref<unknown>(null)
const page = ref(0)
const total = ref<number | null>(null)
let requestSeq = 0

const rankingSites = computed<SiteInfo[]>(() =>
  store.enabledSites.filter((s) => s.rankings === true && !s.unavailable),
)

const boards = computed<BoardRef[]>(() => {
  const list: BoardRef[] = []
  for (const site of rankingSites.value) {
    const manifest = manifests[site.key]
    if (!manifest) continue
    for (const board of manifest.rankings ?? []) {
      if (!board || !board.key) continue
      const boardSection = board.section ?? (site.rankingOnly ? 'market' : 'site')
      list.push({ siteKey: site.key, board: { ...board, section: boardSection } })
    }
  }
  return list.filter((ref) => section.value === 'all' || ref.board.section === section.value)
})

const groupedBoards = computed(() => {
  const groups: { site: SiteInfo; boards: BoardRef[] }[] = []
  for (const ref of boards.value) {
    const site = store.siteMap.get(ref.siteKey)
    if (!site) continue
    let group = groups.find((g) => g.site.key === site.key)
    if (!group) {
      group = { site, boards: [] }
      groups.push(group)
    }
    group.boards.push(ref)
  }
  return groups
})

const active = computed<BoardRef | null>(() => boards.value.find((b) => keyOf(b) === activeKey.value) ?? null)
const activeSite = computed(() => (active.value ? store.siteMap.get(active.value.siteKey) : undefined))
const activeSpec = computed(() => {
  if (!active.value) return []
  const board = active.value.board
  if (board.options?.length) return board.options
  if (board.feed) {
    const feed = manifests[active.value.siteKey]?.feeds?.find((f) => f.key === board.feed)
    return feed?.options ?? []
  }
  return []
})
const optionScope = computed(() => (active.value ? keyOf(active.value) : ''))

function keyOf(ref: BoardRef) {
  return `${ref.siteKey}:${ref.board.key}`
}

function defaultOptionValue(spec: any, board: RankingSpec, siteKey: string) {
  const dynamic = board.dynamic && !spec.values?.length
  if (dynamic) {
    const list = dynamicValues[`${siteKey}:${board.key}:${spec.key}`] ?? []
    return list[0]?.value ?? ''
  }
  if (spec.default !== undefined) return spec.default
  return (spec.values ?? spec.options ?? [])[0]?.value ?? ''
}

function initOptions() {
  if (!active.value) return
  const ref = active.value
  const values: Record<string, any> = {}
  for (const spec of activeSpec.value) {
    const key = `${ref.siteKey}:${ref.board.key}:${spec.key}`
    values[spec.key] = defaultOptionValue(spec, ref.board, ref.siteKey)
  }
  boardOptions[optionScope.value] = values
}

function valueList(spec: any) {
  const list = spec.values ?? spec.options ?? []
  if (!spec.dynamic) return list
  const key = active.value ? `${active.value.siteKey}:${active.value.board.key}:${spec.key}` : ''
  return list.length ? list : dynamicValues[key] ?? []
}

async function loadDynamic() {
  const ref = active.value
  if (!ref || !ref.board.dynamic) return
  try {
    const result = await api.browse<any[]>(ref.siteKey, 'rankingOptions', [ref.board.key])
    if (Array.isArray(result)) {
      for (const spec of activeSpec.value) {
        dynamicValues[`${ref.siteKey}:${ref.board.key}:${spec.key}`] = result.filter((v) => v && v.value !== undefined)
      }
    }
  } catch {
    /* dynamic options may be optional */
  }
}

async function selectBoard(ref: BoardRef, updateRoute = true) {
  activeKey.value = keyOf(ref)
  if (updateRoute) router.replace({ name: 'rankings', query: { site: ref.siteKey, board: ref.board.key } })
  initOptions()
  rows.value = []
  error.value = ''
  page.value = 0
  cursor.value = null
  hasNext.value = false
  total.value = null
  await loadDynamic()
  initOptions()
  void loadPage(true)
}

async function loadPage(reset: boolean) {
  const ref = active.value
  if (!ref) return
  const seq = ++requestSeq
  if (reset) {
    loading.value = true
    rows.value = []
    page.value = 0
    cursor.value = null
    hasNext.value = false
  } else loadingMore.value = true
  error.value = ''
  const options = { ...(boardOptions[optionScope.value] ?? {}) }
  for (const key of Object.keys(options)) if (options[key] === '' || options[key] == null) delete options[key]
  const nextPage = page.value + 1
  try {
    const result = await api.browse<{ items?: RankingRow[]; hasNext?: boolean; cursor?: unknown; page?: number; total?: number }>(
      ref.siteKey,
      'ranking',
      [ref.board.key, { page: nextPage, offset: rows.value.length, cursor: reset ? null : cursor.value, options }],
    )
    if (seq !== requestSeq) return
    const items = (result.items ?? []).filter((i) => i && (i.title || i.id))
    rows.value = reset ? items : [...rows.value, ...items]
    page.value = nextPage
    cursor.value = result.cursor ?? null
    hasNext.value = !!result.hasNext
    total.value = result.total ?? null
  } catch (e: any) {
    if (seq !== requestSeq) return
    error.value = e?.message ?? '榜单加载失败'
  } finally {
    if (seq === requestSeq) {
      loading.value = false
      loadingMore.value = false
    }
  }
}

function onOptionChange() {
  void loadPage(true)
}

function openRow(row: RankingRow) {
  const ref = active.value
  if (!ref) return
  if (row.workId) {
    router.push({ name: 'work', params: { source: ref.siteKey, id: String(row.workId) } })
    return
  }
  if (row.url) {
    openExternal(row.url)
    return
  }
  const keyword = String(row.keyword || row.title || '').trim()
  if (keyword) {
    if (activeSite.value?.search) router.push({ name: 'site', params: { key: ref.siteKey }, query: { keyword } })
    else router.push({ name: 'search', query: { q: keyword } })
  }
}

function searchRow(row: RankingRow) {
  const ref = active.value
  if (!ref) return
  const keyword = String(row.keyword || row.title || '').trim()
  if (!keyword) return
  router.push({ name: 'site', params: { key: ref.siteKey }, query: { keyword } })
}

async function loadManifests() {
  loadingManifests.value = true
  const sites = rankingSites.value
  await Promise.all(
    sites.map(async (site) => {
      try {
        manifests[site.key] = await api.siteManifest(site.key)
      } catch {
        manifests[site.key] = null
      }
    }),
  )
  loadingManifests.value = false
  pickInitial()
}

function pickInitial() {
  if (boards.value.length === 0) return
  const qSite = typeof route.query.site === 'string' ? route.query.site : ''
  const qBoard = typeof route.query.board === 'string' ? route.query.board : ''
  const preferred =
    boards.value.find((ref) => ref.siteKey === qSite && ref.board.key === qBoard) ??
    boards.value.find((ref) => ref.siteKey === qSite) ??
    boards.value[0]
  if (preferred && keyOf(preferred) !== activeKey.value) void selectBoard(preferred, false)
}

watch(section, () => {
  if (!boards.value.some((ref) => keyOf(ref) === activeKey.value)) pickInitial()
})

onMounted(() => {
  void loadManifests()
})

onActivated(() => {
  // A cached rankings page may be re-opened with a different `?site=` query
  // (for example from a site page); switch board only when the query asks for it.
  if (loadingManifests.value || !active.value) return
  const qSite = typeof route.query.site === 'string' ? route.query.site : ''
  const qBoard = typeof route.query.board === 'string' ? route.query.board : ''
  if (qSite && (active.value.siteKey !== qSite || (qBoard && active.value.board.key !== qBoard))) {
    const preferred =
      boards.value.find((ref) => ref.siteKey === qSite && ref.board.key === qBoard) ??
      boards.value.find((ref) => ref.siteKey === qSite)
    if (preferred) void selectBoard(preferred, false)
  }
})
</script>

<template>
  <div class="page rankings-page">
    <div class="page-head">
      <div>
        <h1 class="page-title">排行榜</h1>
        <p class="sub">浏览各站点官方榜单与热门排行，按分类挑选值得一看的作品</p>
      </div>
      <div class="seg">
        <button :class="{ active: section === 'all' }" @click="section = 'all'">全部</button>
        <button :class="{ active: section === 'site' }" @click="section = 'site'">站点榜</button>
        <button :class="{ active: section === 'market' }" @click="section = 'market'">市场榜</button>
      </div>
    </div>

    <div v-if="loadingManifests" class="loading-block"><span class="spinner spinner-lg" /> 正在读取各站点榜单配置…</div>

    <div v-else-if="boards.length === 0" class="card">
      <EmptyState :icon="Trophy" title="暂无可用的排行榜" desc="当前启用的站点中没有声明榜单能力，前往站点管理启用更多站点后再试。">
        <button class="btn btn-primary" @click="router.push('/sites')">前往站点管理</button>
      </EmptyState>
    </div>

    <div v-else class="rank-layout">
      <!-- Board list -->
      <aside class="rank-side card">
        <div v-for="group in groupedBoards" :key="group.site.key" class="rank-group">
          <button class="rank-site" @click="router.push({ name: 'site', params: { key: group.site.key } })">
            <SiteAvatar :name="group.site.name" :color="group.site.color" size="sm" :site-key="group.site.key" />
            <span class="ellipsis">{{ group.site.name }}</span>
            <ChevronRight />
          </button>
          <button
            v-for="ref in group.boards"
            :key="keyOf(ref)"
            class="rank-board"
            :class="{ active: activeKey === keyOf(ref) }"
            @click="selectBoard(ref)"
          >
            <Trophy />
            <span class="ellipsis">{{ ref.board.label || ref.board.key }}</span>
            <span v-if="ref.board.metric" class="rb-metric ellipsis">{{ ref.board.metric }}</span>
          </button>
        </div>
      </aside>

      <!-- Content -->
      <section class="rank-main">
        <template v-if="active">
          <div class="rank-head card">
            <div class="rh-main">
              <SiteAvatar :name="activeSite?.name" :color="activeSite?.color" size="lg" :site-key="active.siteKey" />
              <div class="grow" style="min-width: 0">
                <div class="row gap-8 wrap">
                  <h2>{{ active.board.label || active.board.key }}</h2>
                  <span class="badge badge-soft">{{ categoryLabel(active.board.category) }}</span>
                  <span v-if="active.board.metric" class="badge badge-muted">{{ active.board.metric }}</span>
                  <span class="badge badge-muted">{{ active.board.section === 'market' ? '市场榜' : '站点榜' }}</span>
                </div>
                <div class="rh-sub">
                  <span>{{ activeSite?.name }}</span>
                  <span v-if="total !== null">· 共 {{ total }} 条</span>
                  <span v-if="active.board.kind && active.board.kind !== 'work'">· {{ active.board.kind }}</span>
                </div>
              </div>
              <button class="btn btn-ghost btn-sm" :disabled="loading" @click="loadPage(true)"><RefreshCw /> 刷新</button>
            </div>
            <div v-if="activeSpec.length > 0" class="rank-options">
              <div v-for="spec in activeSpec" :key="spec.key" class="ro-field">
                <label>{{ spec.label }}</label>
                <select
                  class="select"
                  :value="(boardOptions[optionScope] ?? {})[spec.key]"
                  @change="(boardOptions[optionScope] ??= {})[spec.key] = ($event.target as HTMLSelectElement).value; onOptionChange()"
                >
                  <option v-for="v in valueList(spec)" :key="String(v.value)" :value="v.value">{{ v.label }}</option>
                </select>
              </div>
            </div>
          </div>

          <div v-if="error" class="error-banner mt-16">
            <AlertTriangle />
            <div class="grow">
              <div>{{ error }}</div>
              <button class="btn btn-outline btn-sm mt-8" @click="loadPage(true)"><RefreshCw /> 重试</button>
            </div>
          </div>

          <div v-if="loading" class="rank-list mt-16">
            <div v-for="n in 8" :key="n" class="rank-row card">
              <div class="skeleton" style="width: 40px; height: 40px; border-radius: 12px" />
              <div class="skeleton" style="width: 58px; height: 78px; border-radius: 10px" />
              <div class="grow stack gap-8">
                <div class="skeleton" style="height: 16px; width: 55%" />
                <div class="skeleton" style="height: 12px; width: 35%" />
              </div>
            </div>
          </div>

          <div v-else-if="rows.length === 0 && !error" class="card mt-16">
            <EmptyState :icon="Trophy" title="这个榜单暂时没有内容" desc="原站可能暂时不可用，或者该榜单在当前选项下为空。" />
          </div>

          <div v-else class="rank-list mt-16">
            <button
              v-for="(row, index) in rows"
              :key="`${row.id ?? row.title}-${index}`"
              class="rank-row card card-hover"
              @click="openRow(row)"
            >
              <div class="rank-num" :class="{ top: (row.rank ?? index + 1) <= 3 }">{{ row.rank ?? index + 1 }}</div>
              <div class="rank-cover" :style="{ background: hexToRgba(categoryColor(active.board.category), 0.35) }">
                <AsyncImage v-if="row.cover" :source="active.siteKey" :url="row.cover" :alt="row.title || ''" />
                <div v-else class="work-cover-fallback"><CategoryIcon :category="active.board.category" /></div>
              </div>
              <div class="rank-info">
                <div class="rank-title line-clamp-2">{{ row.title || row.id }}</div>
                <div v-if="row.subtitle" class="rank-sub line-clamp-1">{{ row.subtitle }}</div>
                <div class="rank-meta">
                  <span v-if="row.keyword" class="rank-kw ellipsis">检索词：{{ row.keyword }}</span>
                  <span v-if="row.kind && row.kind !== 'work'" class="badge badge-muted">{{ row.kind }}</span>
                  <span v-if="row.score != null" class="badge badge-soft">{{ formatCount(row.score) }}</span>
                </div>
              </div>
              <div class="rank-actions" @click.stop>
                <button v-if="activeSite?.search && (row.keyword || row.title)" class="btn btn-outline btn-sm" @click="searchRow(row)">
                  <Search /> 站内搜索
                </button>
                <button v-if="row.url && !row.workId" class="btn btn-ghost btn-sm" @click="openExternal(row.url)">
                  <ExternalLink /> 原站
                </button>
                <button v-else class="btn btn-soft btn-sm" @click="openRow(row)">
                  查看 <ChevronRight />
                </button>
              </div>
            </button>
          </div>

          <div v-if="hasNext && rows.length > 0" class="load-more-row">
            <button class="btn btn-outline btn-lg" :disabled="loadingMore" @click="loadPage(false)">
              <Loader2 v-if="loadingMore" class="spin" /> {{ loadingMore ? '正在加载…' : '加载更多' }}
            </button>
          </div>
        </template>
      </section>
    </div>
  </div>
</template>

<style scoped>
.rankings-page {
  padding-top: 14px;
}
.rank-layout {
  display: grid;
  grid-template-columns: 250px minmax(0, 1fr);
  gap: 18px;
  align-items: start;
}
.rank-side {
  padding: 10px;
  border-radius: 20px;
  position: sticky;
  top: 0;
  max-height: calc(100vh - 160px);
  overflow-y: auto;
}
.rank-group {
  margin-bottom: 8px;
}
.rank-site {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 8px;
  border-radius: 11px;
  font-size: 13px;
  font-weight: 700;
  color: var(--text);
  text-align: left;
}
.rank-site:hover {
  background: var(--hover);
}
.rank-site .site-avatar {
  box-shadow: none;
}
.rank-site svg {
  width: 13px;
  height: 13px;
  margin-left: auto;
  color: var(--text-3);
  flex-shrink: 0;
}
.rank-board {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 8px 10px 8px 14px;
  border-radius: 10px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-2);
  text-align: left;
  transition: all 0.18s;
  margin-bottom: 2px;
}
.rank-board:hover {
  background: var(--hover);
  color: var(--text);
}
.rank-board.active {
  background: var(--accent-soft);
  color: var(--accent);
}
.rank-board svg {
  width: 13px;
  height: 13px;
  flex-shrink: 0;
}
.rb-metric {
  margin-left: auto;
  font-size: 10.5px;
  font-weight: 500;
  color: var(--text-3);
  max-width: 70px;
}
.rank-head {
  padding: 18px 20px;
  border-radius: 20px;
}
.rh-main {
  display: flex;
  align-items: center;
  gap: 14px;
}
.rh-main h2 {
  font-size: 20px;
  font-weight: 800;
  letter-spacing: -0.02em;
}
.rh-sub {
  margin-top: 5px;
  font-size: 12px;
  color: var(--text-3);
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
}
.rank-options {
  display: flex;
  gap: 12px;
  flex-wrap: wrap;
  margin-top: 14px;
  padding-top: 14px;
  border-top: 1px solid var(--border);
}
.ro-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 150px;
}
.ro-field label {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-3);
}
.ro-field .select {
  height: 36px;
  border-radius: 10px;
  font-size: 12.5px;
}
.rank-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.rank-row {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 12px 16px;
  border-radius: 18px;
  text-align: left;
  cursor: pointer;
  min-width: 0;
}
.rank-num {
  width: 38px;
  height: 38px;
  border-radius: 12px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 16px;
  font-weight: 800;
  font-style: italic;
  color: var(--text-3);
  background: var(--hover);
  flex-shrink: 0;
}
.rank-num.top {
  background: var(--accent-grad);
  color: #fff;
  box-shadow: 0 8px 18px -8px var(--accent-glow);
}
.rank-cover {
  width: 58px;
  height: 78px;
  border-radius: 10px;
  overflow: hidden;
  flex-shrink: 0;
  position: relative;
}
.rank-info {
  flex: 1;
  min-width: 0;
}
.rank-title {
  font-size: 14px;
  font-weight: 700;
  line-height: 1.4;
}
.rank-sub {
  font-size: 12px;
  color: var(--text-3);
  margin-top: 3px;
}
.rank-meta {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 6px;
  flex-wrap: wrap;
}
.rank-kw {
  font-size: 11.5px;
  color: var(--text-3);
  max-width: 320px;
}
.rank-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.load-more-row {
  display: flex;
  justify-content: center;
  margin-top: 22px;
}
.spin {
  animation: spin 0.8s linear infinite;
}
@media (max-width: 1020px) {
  .rank-layout {
    grid-template-columns: 1fr;
  }
  .rank-side {
    position: static;
    max-height: 280px;
  }
}
</style>
