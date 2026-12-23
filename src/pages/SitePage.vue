<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  AlertTriangle,
  ArrowLeft,
  CheckCircle2,
  ChevronDown,
  ExternalLink,
  Globe2,
  KeyRound,
  Loader2,
  LogIn,
  LogOut,
  RefreshCw,
  Search,
  Settings2,
  Sparkles,
  Trophy,
  X,
} from 'lucide-vue-next'
import {
  api,
  type AccountField,
  type FeedOptionValue,
  type FeedSpec,
  type OptionSpec,
  type SiteInfo,
  type SiteManifest,
  type WorkItem,
  type WorkPage,
} from '../api'
import EmptyState from '../components/EmptyState.vue'
import Modal from '../components/Modal.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import WorkGrid from '../components/WorkGrid.vue'
import { useAppStore } from '../store'
import { categoryLabel, hexToRgba, TYPE_LABELS, workPageItems } from '../utils'

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const siteKey = computed(() => String(route.params.key ?? ''))
const site = computed<SiteInfo | undefined>(() => store.siteMap.get(siteKey.value))
const manifest = ref<SiteManifest | null>(null)
const manifestLoading = ref(false)
const manifestError = ref('')

const feeds = computed<FeedSpec[]>(() => (manifest.value?.feeds ?? []).filter((f) => f && f.key))
const currentFeed = ref('')
const mode = ref<'feed' | 'search'>('feed')
const keyword = ref('')
const searchInput = ref('')
const activeFilters = reactive<Record<string, any>>({})
const feedOptions = reactive<Record<string, any>>({})

const items = ref<WorkItem[]>([])
const page = ref(0)
const cursor = ref<unknown>(null)
const hasNext = ref(false)
const loading = ref(false)
const loadingMore = ref(false)
const error = ref('')
const initialized = ref(false)
let requestSeq = 0

// account
const accountOpen = ref(false)
const accountLoading = ref(false)
const accountError = ref('')
const account = ref<{ loggedIn: boolean; name: string; configured: boolean } | null>(null)
const accountValues = reactive<Record<string, string>>({})

const bannerOpen = ref(true)

const capabilities = computed<Record<string, any>>(() => manifest.value?.capabilities ?? {})
const accent = computed(() => site.value?.color || '#8b7bff')
const heroStyle = computed(() => ({
  background: `linear-gradient(120deg, ${hexToRgba(accent.value, 0.34)} 0%, ${hexToRgba(accent.value, 0.08)} 45%, var(--surface) 100%)`,
  borderColor: hexToRgba(accent.value, 0.25),
}))
const currentFeedSpec = computed(() => feeds.value.find((f) => f.key === currentFeed.value))
const optionSpecs = computed<OptionSpec[]>(() =>
  mode.value === 'feed' ? (currentFeedSpec.value?.options ?? []) : (manifest.value?.searchFilters ?? []),
)
const activeOptions = computed(() => (mode.value === 'feed' ? feedOptions : activeFilters))
const supportsSearch = computed(() => capabilities.value.search === true)
const supportsRankings = computed(() => capabilities.value.rankings === true || (manifest.value?.rankings?.length ?? 0) > 0)
const isRankingOnly = computed(() => site.value?.rankingOnly === true || (!feeds.value.length && supportsRankings.value))
const accountSpec = computed(() => manifest.value?.account)
const hasAccount = computed(() => !!accountSpec.value && (site.value?.accountRequired || site.value?.accountStatus || !!accountSpec.value?.fields?.length))

function defaultsFor(specs: OptionSpec[] | undefined, target: Record<string, any>) {
  for (const key of Object.keys(target)) delete target[key]
  for (const spec of specs ?? []) {
    if (!spec || !spec.key) continue
    if (spec.default !== undefined) target[spec.key] = spec.default
    else if (spec.type === 'multi') target[spec.key] = []
    else if (spec.type === 'switch') target[spec.key] = false
    else if (spec.type === 'select' || !spec.type) target[spec.key] = valueList(spec)[0]?.value ?? ''
    else if (spec.type === 'number') target[spec.key] = ''
    else target[spec.key] = ''
  }
}

function cleanOptions(source: Record<string, any>): Record<string, any> {
  const out: Record<string, any> = {}
  for (const [key, value] of Object.entries(source)) {
    if (value === '' || value === null || value === undefined) continue
    if (Array.isArray(value) && value.length === 0) continue
    out[key] = value
  }
  return out
}

function valueList(spec: OptionSpec): FeedOptionValue[] {
  return spec.values ?? spec.options ?? []
}

async function loadManifest() {
  manifestLoading.value = true
  manifestError.value = ''
  try {
    manifest.value = await api.siteManifest(siteKey.value)
    if (manifest.value.color && site.value && !site.value.color) site.value.color = manifest.value.color
    const initialFeed =
      String(route.query.feed || '') ||
      manifest.value.defaultFeed ||
      site.value?.entryFeed?.key ||
      feeds.value[0]?.key ||
      ''
    currentFeed.value = feeds.value.some((f) => f.key === initialFeed) ? initialFeed : feeds.value[0]?.key ?? ''
    defaultsFor(feeds.value.find((f) => f.key === currentFeed.value)?.options, feedOptions)
    defaultsFor(manifest.value.searchFilters, activeFilters)
    const queryKeyword = typeof route.query.keyword === 'string' ? route.query.keyword : ''
    const queryFilters = typeof route.query.filters === 'string' && route.query.filters ? route.query.filters : ''
    if (queryFilters) {
      try {
        Object.assign(activeFilters, JSON.parse(queryFilters))
      } catch {
        /* ignore malformed filter payload */
      }
    }
    if (queryKeyword) {
      keyword.value = queryKeyword
      searchInput.value = queryKeyword
      mode.value = 'search'
    } else if (isRankingOnly.value) {
      mode.value = 'feed'
    }
    if (hasAccount.value) void loadAccount()
  } catch (e: any) {
    manifestError.value = e?.message ?? '无法读取站点配置'
  } finally {
    manifestLoading.value = false
  }
}

async function loadAccount() {
  accountLoading.value = true
  try {
    account.value = await api.siteAccount(siteKey.value)
  } catch {
    account.value = null
  } finally {
    accountLoading.value = false
  }
}

async function loadPage(reset: boolean) {
  if (isRankingOnly.value && !keyword.value) {
    initialized.value = true
    return
  }
  if (reset) {
    page.value = 0
    cursor.value = null
    hasNext.value = false
    error.value = ''
    items.value = []
    initialized.value = true
  }
  const seq = ++requestSeq
  const targetPage = page.value + 1
  if (reset) loading.value = true
  else loadingMore.value = true
  error.value = ''
  try {
    let result: WorkPage
    if (mode.value === 'search' && keyword.value.trim()) {
      result = await api.browse<WorkPage>(siteKey.value, 'search', [
        {
          keyword: keyword.value.trim(),
          page: targetPage,
          cursor: targetPage === 1 ? null : cursor.value,
          filters: cleanOptions(activeFilters),
          common: {},
        },
      ])
    } else {
      const feedKey = currentFeed.value || feeds.value[0]?.key || ''
      result = await api.browse<WorkPage>(siteKey.value, 'feed', [
        feedKey,
        {
          page: targetPage,
          cursor: targetPage === 1 ? null : cursor.value,
          options: cleanOptions(feedOptions),
          common: {},
        },
      ])
    }
    if (seq !== requestSeq) return
    const fresh = workPageItems(result)
    if (targetPage === 1) items.value = fresh
    else {
      const seen = new Set(items.value.map((w) => w.id))
      items.value = [...items.value, ...fresh.filter((w) => !seen.has(w.id))]
    }
    page.value = targetPage
    cursor.value = result.cursor ?? null
    hasNext.value = !!result.hasNext
    if (targetPage === 1 && items.value.length === 0 && !result.hasNext) {
      // keep empty state
    }
  } catch (e: any) {
    if (seq !== requestSeq) return
    error.value = e?.message ?? '加载失败'
    if (targetPage === 1) {
      items.value = []
      hasNext.value = false
    }
  } finally {
    if (seq === requestSeq) {
      loading.value = false
      loadingMore.value = false
    }
  }
}

function reload() {
  void loadPage(true)
}

function loadMore() {
  if (loadingMore.value || loading.value || !hasNext.value) return
  void loadPage(false)
}

function selectFeed(key: string) {
  if (mode.value === 'feed' && currentFeed.value === key && initialized.value) return
  mode.value = 'feed'
  currentFeed.value = key
  keyword.value = ''
  defaultsFor(feeds.value.find((f) => f.key === key)?.options, feedOptions)
  reload()
}

function submitSearch() {
  const text = searchInput.value.trim()
  if (!supportsSearch.value) return
  if (!text && mode.value === 'feed') return
  mode.value = 'search'
  keyword.value = text
  if (!text) {
    mode.value = 'feed'
    reload()
    return
  }
  reload()
}

function exitSearch() {
  mode.value = 'feed'
  keyword.value = ''
  searchInput.value = ''
  reload()
}

function onOptionChange() {
  if (mode.value === 'search' && keyword.value) reload()
  else if (mode.value === 'feed') reload()
}

function onOptionInput(spec: OptionSpec, event: Event) {
  const target = event.target as HTMLInputElement | HTMLSelectElement
  const value = spec.type === 'number' ? (target.value === '' ? '' : Number(target.value)) : target.value
  activeOptions.value[spec.key] = value
  if (spec.type !== 'text' && spec.type !== 'number') onOptionChange()
}

function toggleMulti(spec: OptionSpec, value: string | number) {
  const list: (string | number)[] = Array.isArray(activeOptions.value[spec.key]) ? [...activeOptions.value[spec.key]] : []
  // single-select style chips for simplicity when values are few
  activeOptions.value[spec.key] = list.includes(value) ? list.filter((v) => v !== value) : [...list, value]
  onOptionChange()
}

function defaultOf(spec: OptionSpec) {
  if (spec.default !== undefined && spec.default !== null) return spec.default
  const list = valueList(spec)
  return list[0]?.value ?? ''
}

function isSelected(spec: OptionSpec, value: string | number) {
  const current = activeOptions.value[spec.key]
  if (Array.isArray(current)) return current.map(String).includes(String(value))
  return String(current ?? '') === String(value)
}

function pickValue(spec: OptionSpec, value: string | number) {
  activeOptions.value[spec.key] = value
  onOptionChange()
}

function openAccount() {
  accountError.value = ''
  for (const key of Object.keys(accountValues)) delete accountValues[key]
  accountOpen.value = true
}

async function submitAccount() {
  accountError.value = ''
  const values: Record<string, string> = {}
  for (const field of accountSpec.value?.fields ?? []) {
    if (accountValues[field.key]) values[field.key] = accountValues[field.key]
  }
  if (Object.keys(values).length === 0) {
    accountError.value = '请填写登录信息'
    return
  }
  accountLoading.value = true
  try {
    account.value = await api.signIn(siteKey.value, values)
    if (account.value.loggedIn) {
      store.toast(`已登录 ${account.value.name || siteKey.value}`, 'success')
      accountOpen.value = false
      if (initialized.value) reload()
    } else {
      accountError.value = '登录未成功，请检查凭据后重试'
    }
  } catch (e: any) {
    accountError.value = e?.message ?? '登录失败'
  } finally {
    accountLoading.value = false
  }
}

async function logout() {
  accountLoading.value = true
  try {
    await api.signOut(siteKey.value)
    account.value = { loggedIn: false, name: '', configured: false }
    store.toast('已退出登录', 'success')
    accountOpen.value = false
  } catch (e: any) {
    accountError.value = e?.message ?? '退出失败'
  } finally {
    accountLoading.value = false
  }
}

function copyHomepage(homepage: string) {
  navigator.clipboard?.writeText(homepage).catch(() => undefined)
  store.toast('已复制主页地址', 'success')
}

function goRankings() {
  router.push({ name: 'rankings', query: { site: siteKey.value } })
}

onMounted(async () => {
  await loadManifest()
  if (!isRankingOnly.value) reload()
})
</script>

<template>
  <div class="page site-page">
    <div v-if="manifestLoading" class="loading-block">
      <span class="spinner spinner-lg" /> 正在读取站点配置…
    </div>

    <EmptyState v-else-if="!site" :icon="Globe2" title="找不到这个站点" desc="站点可能已被禁用或移除。">
      <button class="btn btn-primary" @click="router.push('/sites')">前往站点管理</button>
    </EmptyState>

    <template v-else>
      <!-- Site hero -->
      <section class="site-hero" :style="heroStyle">
        <div class="sh-glow" :style="{ background: accent }" />
        <div class="sh-main">
          <SiteAvatar :name="site.name" :color="site.color" size="xl" :site-key="site.key" />
          <div class="sh-info">
            <div class="row gap-8 wrap">
              <h1>{{ site.name || site.key }}</h1>
              <span class="badge badge-soft">{{ categoryLabel(site.category) }}</span>
              <span class="badge badge-muted">{{ TYPE_LABELS[site.type ?? ''] ?? site.type }}</span>
              <span v-if="manifest?.version" class="badge badge-muted">v{{ manifest.version }}</span>
            </div>
            <p class="sh-desc">{{ site.description || manifest?.description || '暂无站点简介' }}</p>
            <div class="sh-meta">
              <span v-if="site.enabled !== false"><span class="dot-live" /> 已启用</span>
              <span v-if="feeds.length">{{ feeds.length }} 个内容入口</span>
              <span v-if="supportsSearch">支持搜索</span>
              <span v-if="supportsRankings">提供榜单</span>
              <button v-if="manifest?.homepage" class="sh-link" @click="copyHomepage(manifest.homepage!)">
                <Globe2 /> {{ manifest.homepage.replace(/^https?:\/\//, '').split('/')[0] }} <ExternalLink />
              </button>
            </div>
          </div>
        </div>
        <div class="sh-actions">
          <button v-if="hasAccount" class="btn btn-outline" @click="openAccount">
            <CheckCircle2 v-if="account?.loggedIn" style="color: #34d399" />
            <LogIn v-else />
            {{ account?.loggedIn ? `已登录 · ${account.name || '账号'}` : '登录站点账号' }}
          </button>
          <button class="btn btn-ghost" @click="router.push({ name: 'sites', query: { site: site.key } })">
            <Settings2 /> 站点设置
          </button>
          <button class="btn btn-ghost" @click="router.push('/sites')"><ArrowLeft /> 全部站点</button>
        </div>
      </section>

      <!-- Ranking only notice -->
      <div v-if="isRankingOnly" class="card card-pad rank-only mt-16">
        <div class="ro-icon"><Trophy /></div>
        <div class="grow">
          <h3 class="section-title">这是一个榜单 / 资料站点</h3>
          <p class="muted mt-8">该站点不提供内容列表浏览，请前往排行榜页面按分类查看榜单；榜单条目可跳转搜索或打开原站页面。</p>
        </div>
        <button class="btn btn-primary" @click="goRankings"><Trophy /> 查看榜单</button>
      </div>

      <template v-else>
        <!-- Controls -->
        <div class="site-controls card">
          <div class="sc-top">
            <div class="chips sc-feeds">
              <button
                v-for="feed in feeds"
                :key="feed.key"
                class="chip"
                :class="{ active: mode === 'feed' && currentFeed === feed.key }"
                @click="selectFeed(feed.key)"
              >
                {{ feed.label || feed.key }}
              </button>
            </div>
            <form v-if="supportsSearch" class="sc-search" @submit.prevent="submitSearch">
              <Search />
              <input v-model="searchInput" :placeholder="`在 ${site.name} 内搜索…`" spellcheck="false" />
              <button v-if="mode === 'search'" type="button" class="sc-clear" @click="exitSearch"><X /></button>
              <button type="submit" class="btn btn-primary btn-sm">搜索</button>
            </form>
          </div>

          <div v-if="mode === 'search' && manifest?.searchHint" class="info-banner sc-hint">
            <Sparkles /> <span>{{ manifest.searchHint }}</span>
          </div>

          <div v-if="optionSpecs.length > 0" class="sc-options">
            <template v-for="spec in optionSpecs" :key="spec.key">
              <div v-if="spec.type === 'select' || !spec.type" class="opt-field">
                <label>{{ spec.label }}</label>
                <select class="select opt-select" :value="activeOptions[spec.key] ?? defaultOf(spec)" @change="pickValue(spec, ($event.target as HTMLSelectElement).value)">
                  <option v-for="v in valueList(spec)" :key="String(v.value)" :value="v.value">{{ v.label }}</option>
                </select>
              </div>
              <div v-else-if="spec.type === 'switch'" class="opt-field opt-switch">
                <label>{{ spec.label }}</label>
                <button class="switch" :class="{ on: activeOptions[spec.key] === true }" @click="activeOptions[spec.key] = !activeOptions[spec.key]; onOptionChange()" />
              </div>
              <div v-else-if="spec.type === 'number'" class="opt-field">
                <label>{{ spec.label }}</label>
                <input class="input opt-number" type="number" :min="spec.min" :max="spec.max" :step="spec.step" :value="activeOptions[spec.key]" @change="onOptionInput(spec, $event)" />
              </div>
              <div v-else class="opt-field">
                <label>{{ spec.label }}</label>
                <input class="input" :type="spec.type === 'password' ? 'password' : 'text'" :placeholder="spec.placeholder || ''" :value="activeOptions[spec.key]" @change="onOptionInput(spec, $event)" />
              </div>
            </template>
          </div>

          <div v-if="mode === 'search' && keyword" class="sc-result-hint">
            <Search /> 搜索「<b>{{ keyword }}</b>」的结果
            <button class="link-btn" @click="exitSearch">返回 {{ currentFeedSpec?.label || '推荐' }}</button>
          </div>
        </div>

        <!-- Error -->
        <div v-if="error" class="error-banner mt-16">
          <AlertTriangle />
          <div class="grow">
            <div>{{ error }}</div>
            <div class="row gap-8 mt-8 wrap">
              <button class="btn btn-outline btn-sm" @click="reload"><RefreshCw /> 重试</button>
              <button v-if="site.accountRequired" class="btn btn-soft btn-sm" @click="openAccount"><KeyRound /> 登录站点账号</button>
            </div>
          </div>
        </div>

        <!-- Content -->
        <div class="mt-16">
          <WorkGrid :works="items" :source="site.key" :loading="loading" :skeleton-count="15" />
        </div>

        <div v-if="!loading && !error && initialized && items.length === 0" class="card mt-16">
          <EmptyState :icon="Globe2" :title="mode === 'search' ? '没有找到匹配的作品' : '这个入口暂时没有内容'" :desc="mode === 'search' ? '换个关键词，或选择其他入口试试。' : '站点可能暂时无法访问、需要登录，或该分类为空。'">
            <button v-if="mode === 'search'" class="btn btn-outline" @click="exitSearch">返回站点推荐</button>
            <button v-else class="btn btn-outline" @click="reload"><RefreshCw /> 重新加载</button>
          </EmptyState>
        </div>

        <div v-if="hasNext && items.length > 0" class="load-more-row">
          <button class="btn btn-outline btn-lg" :disabled="loadingMore" @click="loadMore">
            <Loader2 v-if="loadingMore" class="spin" />
            {{ loadingMore ? '正在加载…' : '加载更多' }}
          </button>
        </div>
        <div v-else-if="!hasNext && items.length > 0 && !loading" class="end-row">— 已经到底了 —</div>
      </template>
    </template>

    <!-- Account modal -->
    <Modal v-model="accountOpen" :title="`${site?.name ?? ''} 账号`" :subtitle="accountSpec?.hint || '登录信息仅保存在本机，用于访问需要登录的内容。'" width="460px">
      <div v-if="account?.loggedIn" class="account-current">
        <div class="ac-avatar">{{ (account.name || site?.name || '?').slice(0, 1).toUpperCase() }}</div>
        <div class="grow">
          <div class="ac-name">{{ account.name || '已登录' }}</div>
          <div class="faint" style="font-size: 12px">登录状态有效</div>
        </div>
        <button class="btn btn-danger btn-sm" :disabled="accountLoading" @click="logout"><LogOut /> 退出登录</button>
      </div>
      <form v-else class="stack" @submit.prevent="submitAccount">
        <div v-if="accountError" class="error-banner"><AlertTriangle /> <span>{{ accountError }}</span></div>
        <div v-if="!accountSpec?.fields?.length" class="info-banner">
          该站点未声明账号表单字段，可能只需要访问网页或导入 Cookie。你仍可在站点管理中清除 Cookie 或配置自定义请求头。
        </div>
        <div v-for="field in (accountSpec?.fields ?? []) as AccountField[]" :key="field.key" class="field">
          <label>{{ field.label || field.key }}</label>
          <textarea
            v-if="field.multiline || accountSpec?.type === 'cookies' || accountSpec?.type === 'session'"
            v-model="accountValues[field.key]"
            class="textarea"
            :placeholder="field.placeholder || ''"
            spellcheck="false"
          />
          <input
            v-else
            v-model="accountValues[field.key]"
            class="input"
            :type="field.secret ? 'password' : 'text'"
            :placeholder="field.placeholder || ''"
            spellcheck="false"
            autocomplete="off"
          />
        </div>
        <p v-if="accountSpec?.type === 'cookies' || accountSpec?.type === 'session'" class="field-hint">
          凭据会发送给原站验证并保存在本机。请勿在公共设备上保存账号。
        </p>
        <button v-if="accountSpec?.fields?.length" type="submit" class="btn btn-primary" :disabled="accountLoading">
          <Loader2 v-if="accountLoading" class="spin" />
          <LogIn v-else /> 登录
        </button>
      </form>
    </Modal>
  </div>
</template>

<style scoped>
.site-hero {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 22px;
  padding: 26px 28px;
  border-radius: 26px;
  border: 1px solid var(--border);
  overflow: hidden;
  flex-wrap: wrap;
}
.sh-glow {
  position: absolute;
  width: 300px;
  height: 300px;
  left: -60px;
  top: -140px;
  border-radius: 50%;
  opacity: 0.22;
  filter: blur(70px);
  pointer-events: none;
}
.sh-main {
  display: flex;
  align-items: center;
  gap: 20px;
  position: relative;
  min-width: 0;
  flex: 1;
}
.sh-info {
  min-width: 0;
}
.sh-info h1 {
  font-size: 28px;
  font-weight: 800;
  letter-spacing: -0.035em;
}
.sh-desc {
  margin-top: 8px;
  color: var(--text-2);
  font-size: 13.5px;
  line-height: 1.65;
  max-width: 720px;
}
.sh-meta {
  display: flex;
  align-items: center;
  gap: 14px;
  flex-wrap: wrap;
  margin-top: 12px;
  font-size: 12px;
  color: var(--text-3);
}
.sh-meta > span {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.sh-link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--accent);
  font-weight: 600;
  font-size: 12px;
}
.sh-link svg {
  width: 12px;
  height: 12px;
}
.sh-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  position: relative;
}
.rank-only {
  display: flex;
  align-items: center;
  gap: 18px;
  flex-wrap: wrap;
}
.ro-icon {
  width: 54px;
  height: 54px;
  border-radius: 17px;
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.ro-icon svg {
  width: 24px;
  height: 24px;
}
.site-controls {
  margin-top: 18px;
  padding: 16px 18px;
  border-radius: 20px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.sc-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  flex-wrap: wrap;
}
.sc-feeds {
  flex: 1;
  min-width: 240px;
}
.sc-search {
  position: relative;
  display: flex;
  align-items: center;
  width: min(360px, 100%);
  flex-shrink: 0;
}
.sc-search > svg {
  position: absolute;
  left: 13px;
  width: 15px;
  height: 15px;
  color: var(--text-3);
  pointer-events: none;
}
.sc-search input {
  width: 100%;
  height: 38px;
  border-radius: 12px;
  background: var(--input-bg);
  border: 1px solid var(--border);
  padding: 0 88px 0 36px;
  outline: none;
  font-size: 13px;
  color: var(--text);
  user-select: text;
  transition: all 0.2s;
}
.sc-search input:focus {
  border-color: rgba(var(--accent-rgb), 0.6);
  box-shadow: 0 0 0 3px var(--accent-ring);
}
.sc-search .btn {
  position: absolute;
  right: 4px;
  height: 30px;
  border-radius: 9px;
  padding: 0 12px;
}
.sc-clear {
  position: absolute;
  right: 72px;
  width: 22px;
  height: 22px;
  border-radius: 7px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-3);
}
.sc-clear:hover {
  background: var(--hover);
  color: var(--text);
}
.sc-clear svg {
  width: 13px;
  height: 13px;
}
.sc-hint {
  padding: 10px 13px;
  font-size: 12.5px;
}
.sc-options {
  display: flex;
  align-items: flex-end;
  gap: 12px;
  flex-wrap: wrap;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}
.opt-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 150px;
}
.opt-field label {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-3);
}
.opt-select {
  height: 36px;
  border-radius: 10px;
  font-size: 12.5px;
  min-width: 150px;
}
.opt-number {
  height: 36px;
  width: 120px;
  border-radius: 10px;
  font-size: 12.5px;
}
.opt-switch {
  min-width: 0;
  align-items: flex-start;
}
.sc-result-hint {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 12.5px;
  color: var(--text-2);
  flex-wrap: wrap;
}
.sc-result-hint svg {
  width: 14px;
  height: 14px;
  color: var(--accent);
}
.sc-result-hint b {
  color: var(--accent);
}
.load-more-row {
  display: flex;
  justify-content: center;
  margin-top: 30px;
}
.end-row {
  text-align: center;
  color: var(--text-3);
  font-size: 12px;
  padding: 28px 0 6px;
  letter-spacing: 0.08em;
}
.account-current {
  display: flex;
  align-items: center;
  gap: 12px;
}
.ac-avatar {
  width: 46px;
  height: 46px;
  border-radius: 14px;
  background: var(--accent-grad);
  color: #fff;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 19px;
  font-weight: 800;
  flex-shrink: 0;
}
.ac-name {
  font-size: 14.5px;
  font-weight: 700;
}
.spin {
  animation: spin 0.8s linear infinite;
}
</style>
