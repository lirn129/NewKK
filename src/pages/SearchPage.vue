<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  AlertTriangle,
  Check,
  ChevronDown,
  Clock3,
  ExternalLink,
  Globe2,
  Loader2,
  RefreshCw,
  Search,
  SlidersHorizontal,
  Sparkles,
  X,
} from 'lucide-vue-next'
import { api, type SiteInfo, type WorkItem, type WorkPage } from '../api'
import EmptyState from '../components/EmptyState.vue'
import Modal from '../components/Modal.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import WorkGrid from '../components/WorkGrid.vue'
import { useAppStore } from '../store'
import { categoryLabel, workPageItems } from '../utils'

interface SiteState {
  status: 'idle' | 'loading' | 'done' | 'error'
  items: WorkItem[]
  error: string
  page: number
  cursor: unknown
  hasNext: boolean
  loadingMore: boolean
  total: number | null
}

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const DEFAULT_KEYS = [
  'ehentai', 'nhentai', 'wnacg', 'jm', 'hanime1', 'eporner', 'pornhub', 'xvideos',
  'feed51cg', 'danbooru', 'gelbooru', 'pixiv', 'hentaiasmr', 'asmrhoney', 'redgifs', 'iwara',
]

const domainFilters = [
  { key: 'all', label: '全部' },
  { key: 'twoD', label: '二次元' },
  { key: 'threeD', label: '三次元' },
  { key: 'asmr', label: '音声' },
  { key: 'novel', label: '小说' },
  { key: 'feed', label: '吃瓜' },
]

const query = ref('')
const submitted = ref('')
const domain = ref('all')
const selectedKeys = ref<string[]>([])
const siteStates = reactive<Record<string, SiteState>>({})
const refs = ref<{ source: string; id: string }[]>([])
const refsLoading = ref(false)
const activeTab = ref('all')
const pickerOpen = ref(false)
const pickerTemp = ref<string[]>([])
const input = ref<HTMLInputElement | null>(null)
const moreErrorsOpen = ref(false)

let runId = 0
let activeJobs = 0
let requestSeq = 0
const pendingJobs: (() => void)[] = []
const activeRequests = new Set<string>()

function cancelActiveRequests() {
  for (const requestId of [...activeRequests]) {
    activeRequests.delete(requestId)
    void api.cancelRequest(requestId).catch(() => undefined)
  }
}

function pump() {
  while (activeJobs < 5 && pendingJobs.length > 0) {
    activeJobs++
    const job = pendingJobs.shift()!
    job()
  }
}

function enqueue(job: () => Promise<void>) {
  pendingJobs.push(() => {
    job()
      .catch(() => undefined)
      .finally(() => {
        activeJobs--
        pump()
      })
  })
  pump()
}

const searchable = computed(() =>
  store.enabledSites.filter((s) => s.search && !s.reverseOnly && !s.rankingOnly && !s.metadata),
)
const searchableMap = computed(() => new Map(searchable.value.map((s) => [s.key, s])))

function siteInDomain(site: SiteInfo, filter: string): boolean {
  const d = store.domains
  const cat = site.category ?? ''
  if (filter === 'all') return true
  if (filter === 'twoD' || filter === 'threeD') {
    const list = (d.dimension as Record<string, string[]>)[filter] ?? []
    return list.includes(cat)
  }
  if (filter === 'asmr') return cat === 'asmr'
  if (filter === 'novel') return cat === 'novel'
  if (filter === 'feed') return cat === 'feed'
  return true
}

const availableSites = computed(() =>
  [...searchable.value].sort((a, b) => {
    const pa = DEFAULT_KEYS.indexOf(a.key)
    const pb = DEFAULT_KEYS.indexOf(b.key)
    return (pa === -1 ? 99 : pa) - (pb === -1 ? 99 : pb)
  }),
)

const eligibleKeys = computed(() =>
  selectedKeys.value.filter((key) => {
    const site = searchableMap.value.get(key)
    return site && siteInDomain(site, domain.value)
  }),
)

function loadSelection() {
  const saved = Array.isArray(store.settings.aggregateSites) ? (store.settings.aggregateSites as string[]) : []
  let keys = saved.length > 0
    ? saved.filter((key) => searchableMap.value.has(key))
    : DEFAULT_KEYS.filter((key) => searchableMap.value.has(key))
  if (keys.length === 0) keys = searchable.value.slice(0, 12).map((site) => site.key)
  selectedKeys.value = keys
}

function ensureState(key: string): SiteState {
  if (!siteStates[key]) {
    siteStates[key] = { status: 'idle', items: [], error: '', page: 0, cursor: null, hasNext: false, loadingMore: false, total: null }
  }
  return siteStates[key]
}

function runSite(key: string, keyword: string, page: number, cursor: unknown, token: number) {
  const state = ensureState(key)
  if (page === 1) {
    state.status = 'loading'
    state.error = ''
    state.items = []
    state.page = 0
    state.cursor = null
    state.hasNext = false
    state.total = null
  } else {
    state.loadingMore = true
  }
  enqueue(async () => {
    if (token !== runId) return
    const requestId = `search:${token}:${key}:${page}:${++requestSeq}`
    activeRequests.add(requestId)
    try {
      const result = await api.browse<WorkPage>(
        key,
        'search',
        [{ keyword, page, cursor: cursor ?? null, filters: {}, common: {} }],
        requestId,
      )
      if (token !== runId) return
      const items = workPageItems(result)
      if (page === 1) state.items = items
      else {
        const seen = new Set(state.items.map((w) => w.id))
        state.items = [...state.items, ...items.filter((w) => !seen.has(w.id))]
      }
      state.page = page
      state.cursor = result.cursor ?? null
      state.hasNext = !!result.hasNext
      state.total = result.total ?? null
      state.status = 'done'
    } catch (error: any) {
      if (token !== runId) return
      if (error?.code === 'cancelled') {
        if (page === 1) state.status = 'idle'
        return
      }
      if (page === 1) {
        state.status = 'error'
        state.error = error?.message ?? '搜索失败'
      } else {
        state.error = error?.message ?? '加载更多失败'
      }
    } finally {
      activeRequests.delete(requestId)
      if (token === runId) state.loadingMore = false
    }
  })
}

function resetStates() {
  for (const key of Object.keys(siteStates)) delete siteStates[key]
}

async function doSearch(raw?: string) {
  const q = (raw ?? query.value).trim()
  if (!q) {
    submitted.value = ''
    resetStates()
    return
  }
  query.value = q
  if (submitted.value === q && Object.values(siteStates).some((s) => s.status === 'done')) {
    // same keyword re-submitted: refresh
  }
  submitted.value = q
  store.addSearchHistory(q)
  activeTab.value = 'all'
  moreErrorsOpen.value = false
  const token = ++runId
  cancelActiveRequests()
  pendingJobs.length = 0
  resetStates()
  refs.value = []
  refsLoading.value = true
  api
    .searchWorkRefs(q, domain.value === 'all' ? '' : domain.value)
    .then((result) => {
      if (token === runId) refs.value = result
    })
    .catch(() => undefined)
    .finally(() => {
      if (token === runId) refsLoading.value = false
    })
  for (const key of eligibleKeys.value) runSite(key, q, 1, null, token)
}

function refresh() {
  if (!submitted.value) return
  const token = ++runId
  cancelActiveRequests()
  pendingJobs.length = 0
  for (const key of eligibleKeys.value) {
    delete siteStates[key]
    runSite(key, submitted.value, 1, null, token)
  }
}

function loadMore(key: string) {
  const state = siteStates[key]
  if (!state || state.loadingMore || !state.hasNext || !submitted.value) return
  runSite(key, submitted.value, state.page + 1, state.cursor, runId)
}

function openRef(ref: { source: string; id: string }) {
  router.push({ name: 'work', params: { source: ref.source, id: ref.id } })
}

function applyHistory(term: string) {
  query.value = term
  void doSearch(term)
}

function toggleSite(key: string) {
  if (selectedKeys.value.includes(key)) selectedKeys.value = selectedKeys.value.filter((k) => k !== key)
  else selectedKeys.value = [...selectedKeys.value, key]
  persistSelection()
}

function persistSelection() {
  void store.updateSettings({ aggregateSites: [...selectedKeys.value] })
}

function openPicker() {
  pickerTemp.value = [...selectedKeys.value]
  pickerOpen.value = true
}

function pickerToggle(key: string) {
  if (pickerTemp.value.includes(key)) pickerTemp.value = pickerTemp.value.filter((k) => k !== key)
  else pickerTemp.value = [...pickerTemp.value, key]
}

function pickerConfirm() {
  selectedKeys.value = [...pickerTemp.value]
  pickerOpen.value = false
  persistSelection()
  if (submitted.value) doSearch(submitted.value)
}

function pickerSelectAll() {
  pickerTemp.value = pickerTemp.value.length === searchable.value.length ? [] : searchable.value.map((s) => s.key)
}

function pickerDefault() {
  pickerTemp.value = DEFAULT_KEYS.filter((key) => searchableMap.value.has(key))
}

const tabs = computed(() => {
  const list: { key: string; name: string; site?: SiteInfo; count: number; status: string }[] = [
    {
      key: 'all',
      name: '聚合',
      count: totalItems.value.length,
      status: searching.value ? 'loading' : 'done',
    },
  ]
  for (const key of eligibleKeys.value) {
    const state = siteStates[key]
    if (!state) continue
    const site = searchableMap.value.get(key)
    list.push({
      key,
      name: site?.name ?? key,
      site,
      count: state.items.length,
      status: state.status,
    })
  }
  return list
})

const searching = computed(() => Object.values(siteStates).some((s) => s.status === 'loading'))

const totalItems = computed<WorkItem[]>(() => {
  const out: WorkItem[] = []
  for (const key of eligibleKeys.value) {
    const state = siteStates[key]
    if (!state) continue
    // Attach the owning site so cards load covers with the right manifest
    // (headers / cookies / image decrypt) and open the correct detail page.
    for (const item of state.items) out.push({ ...item, source: key })
  }
  return out
})

const failedSites = computed(() =>
  eligibleKeys.value
    .map((key) => ({ key, state: siteStates[key], site: searchableMap.value.get(key) }))
    .filter((row) => row.state?.status === 'error'),
)

const doneCount = computed(() => Object.values(siteStates).filter((s) => s.status === 'done' || s.status === 'error').length)

const activeState = computed(() => siteStates[activeTab.value])

watch(domain, () => {
  // Only react while this search page is the active route.
  if (submitted.value && route.name === 'search') doSearch(submitted.value)
})

onBeforeUnmount(() => {
  cancelActiveRequests()
  pendingJobs.length = 0
})

onMounted(() => {
  loadSelection()
  const initial = typeof route.query.q === 'string' ? route.query.q.trim() : ''
  if (initial) {
    void doSearch(initial)
  } else {
    input.value?.focus()
  }
})
</script>

<template>
  <div class="page search-page page-narrow">
    <div class="page-head">
      <div>
        <h1 class="page-title">搜索</h1>
        <p class="sub">在多个站点中同时搜索，支持粘贴作品链接或番号直达</p>
      </div>
      <div class="row gap-8">
        <button class="btn btn-outline btn-sm" @click="openPicker">
          <SlidersHorizontal /> 搜索站点（{{ selectedKeys.length }}）
        </button>
      </div>
    </div>

    <!-- Search box -->
    <div class="search-hero card">
      <div class="search-input-wrap">
        <Search class="si-icon" />
        <input
          ref="input"
          v-model="query"
          class="si-input"
          placeholder="搜索作品名、标签、作者，或粘贴链接 / 番号…"
          spellcheck="false"
          @keydown.enter="doSearch()"
        />
        <button v-if="query" class="si-clear" @click="query = ''"><X /></button>
        <button class="btn btn-primary si-btn" :disabled="!query.trim() || searching" @click="doSearch()">
          <Loader2 v-if="searching" class="spin" />
          <Search v-else />
          搜索
        </button>
      </div>
      <div class="search-domain-row">
        <div class="chips">
          <button
            v-for="item in domainFilters"
            :key="item.key"
            class="chip chip-sm"
            :class="{ active: domain === item.key }"
            @click="domain = item.key"
          >
            {{ item.label }}
          </button>
        </div>
        <div class="row gap-6 wrap">
          <span class="faint" style="font-size: 12px">已选站点：</span>
          <button
            v-for="key in selectedKeys.slice(0, 6)"
            :key="key"
            class="sel-site"
            :title="`移除 ${searchableMap.get(key)?.name ?? key}`"
            @click="toggleSite(key)"
          >
            <SiteAvatar :name="searchableMap.get(key)?.name" :color="searchableMap.get(key)?.color" size="sm" :site-key="key" />
            <span>{{ searchableMap.get(key)?.name ?? key }}</span>
            <X />
          </button>
          <span v-if="selectedKeys.length > 6" class="faint" style="font-size: 12px">+{{ selectedKeys.length - 6 }}</span>
        </div>
      </div>
    </div>

    <!-- Landing: history & sites -->
    <template v-if="!submitted">
      <div v-if="store.searchHistory.length > 0" class="landing-block">
        <div class="row-between">
          <h3 class="section-title row gap-8"><Clock3 style="width: 17px; height: 17px" /> 搜索历史</h3>
          <button class="link-btn" @click="store.clearSearchHistory()">清空</button>
        </div>
        <div class="chips mt-12">
          <button v-for="term in store.searchHistory" :key="term" class="chip" @click="applyHistory(term)">
            <Clock3 /> {{ term }}
          </button>
        </div>
      </div>

      <div class="landing-block">
        <div class="row-between">
          <h3 class="section-title row gap-8"><Sparkles style="width: 17px; height: 17px" /> 可搜索站点</h3>
          <span class="faint" style="font-size: 12px">{{ searchable.length }} 个站点 · 输入关键词开始跨站搜索</span>
        </div>
        <div class="search-site-grid mt-12">
          <button v-for="site in availableSites" :key="site.key" class="search-site card card-hover" @click="toggleSite(site.key); input?.focus()">
            <SiteAvatar :name="site.name" :color="site.color" size="md" :site-key="site.key" />
            <div class="ss-text">
              <div class="ss-name ellipsis">{{ site.name }}</div>
              <div class="ss-desc ellipsis">{{ categoryLabel(site.category) }} · {{ site.description || site.key }}</div>
            </div>
            <span class="ss-check" :class="{ on: selectedKeys.includes(site.key) }">
              <Check v-if="selectedKeys.includes(site.key)" />
            </span>
          </button>
        </div>
      </div>
    </template>

    <!-- Results -->
    <template v-else>
      <!-- Direct links -->
      <div v-if="refs.length > 0" class="refs-row">
        <button v-for="ref in refs" :key="`${ref.source}:${ref.id}`" class="ref-card card card-hover" @click="openRef(ref)">
          <SiteAvatar :name="store.siteMap.get(ref.source)?.name" :color="store.siteMap.get(ref.source)?.color" size="md" :site-key="ref.source" />
          <div class="ref-text">
            <div class="ref-title">在 {{ store.siteMap.get(ref.source)?.name ?? ref.source }} 直接打开</div>
            <div class="ref-sub ellipsis">作品编号 <b>{{ ref.id }}</b></div>
          </div>
          <ExternalLink class="ref-icon" />
        </button>
      </div>

      <!-- Tabs -->
      <div class="result-bar">
        <div class="result-tabs">
          <button
            v-for="tab in tabs"
            :key="tab.key"
            class="rtab"
            :class="{ active: activeTab === tab.key }"
            @click="activeTab = tab.key"
          >
            <template v-if="tab.site">
              <SiteAvatar :name="tab.site.name" :color="tab.site.color" size="sm" :site-key="tab.site.key" />
            </template>
            <span class="ellipsis">{{ tab.name }}</span>
            <span v-if="tab.status === 'loading'" class="spinner" style="width: 12px; height: 12px; border-width: 2px" />
            <span v-else-if="tab.status === 'error'" class="tab-err">!</span>
            <span v-else class="tab-count">{{ tab.count }}</span>
          </button>
        </div>
        <div class="row gap-8">
          <span class="faint nowrap" style="font-size: 12px">已完成 {{ doneCount }}/{{ eligibleKeys.length }}</span>
          <button class="btn btn-ghost btn-sm" :disabled="searching" @click="refresh"><RefreshCw /> 刷新</button>
        </div>
      </div>

      <div v-if="eligibleKeys.length === 0" class="card" style="margin-top: 18px">
        <EmptyState :icon="Globe2" title="当前筛选条件下没有可搜索的站点" desc="请在「搜索站点」中选择支持搜索的站点，或切换分类。">
          <button class="btn btn-primary" @click="openPicker"><SlidersHorizontal /> 选择站点</button>
        </EmptyState>
      </div>

      <!-- Aggregate -->
      <template v-else-if="activeTab === 'all'">
        <div v-if="totalItems.length > 0" class="mt-16">
          <WorkGrid :works="totalItems" source="" show-site :loading="searching && totalItems.length === 0" />
          <div v-if="searching" class="loading-more">
            <span class="spinner" /> 正在搜索其余站点（{{ doneCount }}/{{ eligibleKeys.length }}）…
          </div>
        </div>
        <div v-else-if="searching" class="mt-16">
          <div class="searching-head"><span class="spinner" /> 正在 {{ eligibleKeys.length }} 个站点中搜索「{{ submitted }}」…</div>
          <WorkGrid :works="[]" source="" loading :skeleton-count="12" />
        </div>
        <div v-else class="card mt-16">
          <EmptyState :icon="Search" title="没有找到相关作品" :desc="`在 ${eligibleKeys.length} 个站点中没有找到「${submitted}」。可以尝试更换关键词、扩大站点选择，或粘贴作品链接直达。`">
            <button class="btn btn-outline" @click="openPicker"><SlidersHorizontal /> 选择更多站点</button>
          </EmptyState>
        </div>
      </template>

      <!-- Single site tab -->
      <template v-else>
        <div v-if="activeState" class="mt-16">
          <div v-if="activeState.status === 'loading'" class="mt-16">
            <WorkGrid :works="[]" :source="activeTab" loading :skeleton-count="10" />
          </div>
          <div v-else-if="activeState.status === 'error'" class="error-banner">
            <AlertTriangle />
            <div class="grow">
              <div>{{ activeState.error }}</div>
              <button class="btn btn-outline btn-sm mt-8" @click="runSite(activeTab, submitted, 1, null, ++runId)"><RefreshCw /> 重试</button>
            </div>
          </div>
          <template v-else>
            <WorkGrid v-if="activeState.items.length > 0" :works="activeState.items" :source="activeTab" :loading="activeState.loadingMore" />
            <div v-else class="card">
              <EmptyState :icon="Search" :title="`${searchableMap.get(activeTab)?.name} 中没有找到结果`" desc="尝试更换关键词，或切换到其他站点标签。" />
            </div>
            <div v-if="activeState.hasNext" class="load-more-row">
              <button class="btn btn-outline btn-lg" :disabled="activeState.loadingMore" @click="loadMore(activeTab)">
                <span v-if="activeState.loadingMore" class="spinner" />
                {{ activeState.loadingMore ? '正在加载…' : '加载更多' }}
              </button>
            </div>
            <div v-else-if="activeState.items.length > 0" class="end-row">— 已经到底了 —</div>
          </template>
        </div>
      </template>

      <!-- Failed sites -->
      <div v-if="failedSites.length > 0" class="failed-sites">
        <button class="failed-toggle" @click="moreErrorsOpen = !moreErrorsOpen">
          <AlertTriangle /> {{ failedSites.length }} 个站点搜索失败
          <ChevronDown :style="{ transform: moreErrorsOpen ? 'rotate(180deg)' : '' }" />
        </button>
        <div v-if="moreErrorsOpen" class="failed-list">
          <div v-for="row in failedSites" :key="row.key" class="failed-row">
            <SiteAvatar :name="row.site?.name" :color="row.site?.color" size="sm" :site-key="row.key" />
            <b>{{ row.site?.name ?? row.key }}</b>
            <span class="ellipsis muted">{{ row.state?.error }}</span>
            <button class="link-btn nowrap" @click="runSite(row.key, submitted, 1, null, ++runId)">重试</button>
          </div>
        </div>
      </div>
    </template>

    <!-- Site picker -->
    <Modal v-model="pickerOpen" title="选择搜索站点" :subtitle="`已选择 ${pickerTemp.length} / ${searchable.length} 个站点`" width="620px">
      <div class="row gap-8 wrap">
        <button class="btn btn-ghost btn-sm" @click="pickerSelectAll">
          {{ pickerTemp.length === searchable.length ? '取消全选' : '全选' }}
        </button>
        <button class="btn btn-ghost btn-sm" @click="pickerDefault">恢复推荐</button>
      </div>
      <div class="picker-list">
        <button
          v-for="site in availableSites"
          :key="site.key"
          class="picker-row"
          :class="{ on: pickerTemp.includes(site.key) }"
          @click="pickerToggle(site.key)"
        >
          <SiteAvatar :name="site.name" :color="site.color" size="md" :site-key="site.key" />
          <div class="grow">
            <div class="pr-name">{{ site.name }}</div>
            <div class="pr-desc ellipsis">{{ categoryLabel(site.category) }} · {{ site.description || site.key }}</div>
          </div>
          <span class="ss-check" :class="{ on: pickerTemp.includes(site.key) }"><Check v-if="pickerTemp.includes(site.key)" /></span>
        </button>
      </div>
      <template #footer>
        <button class="btn btn-ghost" @click="pickerOpen = false">取消</button>
        <button class="btn btn-primary" @click="pickerConfirm">确定（{{ pickerTemp.length }}）</button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.search-hero {
  padding: 20px;
  border-radius: 22px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.search-input-wrap {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
}
.si-icon {
  position: absolute;
  left: 18px;
  width: 20px;
  height: 20px;
  color: var(--text-3);
  pointer-events: none;
}
.si-input {
  flex: 1;
  height: 54px;
  border-radius: 16px;
  background: var(--input-bg);
  border: 1px solid var(--border);
  padding: 0 112px 0 50px;
  font-size: 15px;
  outline: none;
  color: var(--text);
  transition: all 0.2s;
  user-select: text;
}
.si-input:focus {
  border-color: rgba(var(--accent-rgb), 0.6);
  box-shadow: 0 0 0 4px var(--accent-ring);
  background: var(--surface-solid);
}
.si-clear {
  position: absolute;
  right: 112px;
  width: 28px;
  height: 28px;
  border-radius: 9px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-3);
}
.si-clear:hover {
  background: var(--hover);
  color: var(--text);
}
.si-clear svg {
  width: 15px;
  height: 15px;
}
.si-btn {
  position: absolute;
  right: 7px;
  height: 40px;
  border-radius: 12px;
  padding: 0 18px;
}
.search-domain-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  flex-wrap: wrap;
}
.sel-site {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 8px 0 4px;
  border-radius: 9px;
  background: var(--hover);
  font-size: 12px;
  font-weight: 600;
  color: var(--text-2);
  transition: all 0.2s;
}
.sel-site:hover {
  background: rgba(244, 63, 94, 0.14);
  color: #fb7185;
}
.sel-site svg {
  width: 11px;
  height: 11px;
  opacity: 0.6;
}
.landing-block {
  margin-top: 30px;
}
.search-site-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
  gap: 10px;
}
.search-site {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 11px 12px;
  border-radius: 16px;
  text-align: left;
  min-width: 0;
}
.ss-text {
  flex: 1;
  min-width: 0;
}
.ss-name {
  font-size: 13px;
  font-weight: 650;
}
.ss-desc {
  font-size: 11.5px;
  color: var(--text-3);
  margin-top: 2px;
}
.ss-check {
  width: 20px;
  height: 20px;
  border-radius: 7px;
  border: 1.5px solid var(--border-strong);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  transition: all 0.2s;
  color: #fff;
}
.ss-check svg {
  width: 13px;
  height: 13px;
}
.ss-check.on {
  background: var(--accent-grad);
  border-color: transparent;
}
.refs-row {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 12px;
  margin-top: 20px;
}
.ref-card {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 13px 15px;
  border-radius: 18px;
  text-align: left;
  border-color: rgba(var(--accent-rgb), 0.25);
  background: linear-gradient(120deg, var(--accent-soft), var(--surface));
}
.ref-text {
  flex: 1;
  min-width: 0;
}
.ref-title {
  font-size: 13px;
  font-weight: 700;
}
.ref-sub {
  font-size: 12px;
  color: var(--text-3);
  margin-top: 2px;
}
.ref-sub b {
  color: var(--accent);
}
.ref-icon {
  width: 17px;
  height: 17px;
  color: var(--text-3);
}
.result-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  margin-top: 24px;
  flex-wrap: wrap;
}
.result-tabs {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  flex: 1;
  min-width: 0;
}
.rtab {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 36px;
  max-width: 210px;
  padding: 0 12px;
  border-radius: 11px;
  background: var(--surface);
  border: 1px solid var(--border);
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-2);
  transition: all 0.2s;
}
.rtab:hover {
  color: var(--text);
  border-color: var(--border-strong);
}
.rtab.active {
  background: var(--surface-solid);
  color: var(--text);
  border-color: rgba(var(--accent-rgb), 0.45);
  box-shadow: 0 0 0 3px var(--accent-ring);
}
.tab-count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  height: 20px;
  padding: 0 6px;
  border-radius: 99px;
  background: var(--hover);
  font-size: 11px;
  color: var(--text-3);
}
.rtab.active .tab-count {
  background: var(--accent-soft);
  color: var(--accent);
}
.tab-err {
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: rgba(244, 63, 94, 0.2);
  color: #fb7185;
  font-size: 11px;
  font-weight: 800;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}
.searching-head {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--text-2);
  font-size: 13px;
  margin-bottom: 16px;
}
.loading-more {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 28px;
  color: var(--text-3);
  font-size: 13px;
}
.load-more-row {
  display: flex;
  justify-content: center;
  margin-top: 28px;
}
.end-row {
  text-align: center;
  color: var(--text-3);
  font-size: 12px;
  padding: 26px 0 6px;
  letter-spacing: 0.08em;
}
.failed-sites {
  margin-top: 22px;
  border-top: 1px solid var(--border);
  padding-top: 14px;
}
.failed-toggle {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-3);
  padding: 6px 10px;
  border-radius: 9px;
}
.failed-toggle:hover {
  background: var(--hover);
  color: var(--text-2);
}
.failed-toggle svg {
  width: 14px;
  height: 14px;
  transition: transform 0.2s;
}
.failed-list {
  margin-top: 8px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.failed-row {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 8px 12px;
  border-radius: 11px;
  background: var(--hover);
  font-size: 12.5px;
  min-width: 0;
}
.failed-row b {
  white-space: nowrap;
}
.picker-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 420px;
  overflow-y: auto;
  margin: 0 -6px;
  padding: 0 6px;
}
.picker-row {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 8px 10px;
  border-radius: 13px;
  text-align: left;
  transition: background 0.15s;
}
.picker-row:hover {
  background: var(--hover);
}
.picker-row.on {
  background: var(--accent-soft);
}
.pr-name {
  font-size: 13.5px;
  font-weight: 650;
}
.pr-desc {
  font-size: 11.5px;
  color: var(--text-3);
  margin-top: 1px;
}
.spin {
  animation: spin 0.8s linear infinite;
}
</style>
