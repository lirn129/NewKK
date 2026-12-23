<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import {
  AlertTriangle,
  Bell,
  BellOff,
  Check,
  ChevronRight,
  Loader2,
  Plus,
  RefreshCw,
  Rss,
  Trash2,
  UserRound,
} from 'lucide-vue-next'
import { api, type SubscriptionSite } from '../api'
import EmptyState from '../components/EmptyState.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import { useAppStore } from '../store'
import { formatDateTime } from '../utils'

interface TargetRow {
  id: string
  source: string
  label: string
  enabled: boolean
  error: string
  dimension: string
  target: string
  notify: boolean
  baseline: boolean
  lastSuccess: number
}

interface EventRow {
  key: string
  title: string
  unread: boolean
  source: string
  route: { id?: string; title?: string; workId?: string; chapterId?: string; kind?: string }
  createdAt: number
}

const store = useAppStore()
const router = useRouter()

const sites = ref<SubscriptionSite[]>([])
const targets = ref<TargetRow[]>([])
const events = ref<EventRow[]>([])
const loading = ref(true)
const checking = ref(false)
const saving = ref(false)
const errorText = ref('')

const form = reactive({ source: '', dimension: '', input: '', label: '' })

const dimensionLabels: Record<string, string> = {
  author: '作者',
  channel: '频道',
  keyword: '关键词',
  tag: '标签',
  filter: '筛选',
  search: '搜索',
  series: '系列',
  user: '用户',
  playlist: '播放列表',
  category: '分类',
}

const activeSite = computed(() => sites.value.find((s) => s.key === form.source))
const selectedDimension = computed(() => activeSite.value?.dimensions.find((d) => d.key === form.dimension))

const unreadCount = computed(() => events.value.filter((e) => e.unread).length)

function siteName(key: string) {
  return store.siteMap.get(key)?.name ?? key
}

function dimensionLabel(key: string) {
  return dimensionLabels[key] ?? key
}

function setSource(key: string) {
  form.source = key
  const site = sites.value.find((s) => s.key === key)
  form.dimension = site?.dimensions[0]?.key ?? ''
}

async function load() {
  loading.value = true
  try {
    const [siteList, targetList, updates] = await Promise.all([
      api.subscriptionSites(String(store.settings.language ?? 'zh-Hans')),
      api.subscriptionTargets(),
      api.subscriptionUpdates(),
    ])
    sites.value = siteList
    targets.value = (targetList ?? []) as TargetRow[]
    events.value = ((updates?.events ?? []) as EventRow[]).filter(Boolean)
    if (!form.source && sites.value.length > 0) setSource(sites.value[0]!.key)
  } catch (e: any) {
    errorText.value = e?.message ?? '加载订阅信息失败'
  } finally {
    loading.value = false
  }
}

async function refreshData() {
  try {
    const [targetList, updates] = await Promise.all([api.subscriptionTargets(), api.subscriptionUpdates()])
    targets.value = (targetList ?? []) as TargetRow[]
    events.value = ((updates?.events ?? []) as EventRow[]).filter(Boolean)
  } catch (e: any) {
    store.toast(e?.message ?? '刷新失败', 'error')
  }
}

async function addSubscription() {
  if (!form.source || !form.dimension || !form.input.trim()) {
    store.toast('请填写站点、维度和订阅目标', 'info')
    return
  }
  saving.value = true
  try {
    const ok = await api.saveSubscription({
      source: form.source,
      dimension: form.dimension,
      input: form.input.trim(),
      label: form.label.trim(),
    })
    store.toast(ok ? '订阅已保存' : '订阅已更新', 'success')
    form.input = ''
    form.label = ''
    await refreshData()
  } catch (e: any) {
    store.toast(e?.message ?? '保存订阅失败', 'error')
  } finally {
    saving.value = false
  }
}

async function checkNow() {
  checking.value = true
  try {
    const result = await api.checkSubscriptions(true)
    const checked = result?.checked ?? 0
    const failed = result?.failed ?? 0
    store.toast(failed > 0 ? `已检查 ${checked} 个订阅，${failed} 个失败` : `已检查 ${checked} 个订阅，暂无新内容`, failed > 0 ? 'info' : 'success')
    await refreshData()
  } catch (e: any) {
    store.toast(e?.message ?? '检查订阅失败', 'error')
  } finally {
    checking.value = false
  }
}

async function removeTarget(row: TargetRow) {
  try {
    await api.removeSubscription(row.id)
    targets.value = targets.value.filter((t) => t.id !== row.id)
    store.toast('已取消订阅', 'success')
  } catch (e: any) {
    store.toast(e?.message ?? '删除失败', 'error')
  }
}

async function markAllRead() {
  try {
    await api.readAllSubscriptionEvents()
    events.value = events.value.map((e) => ({ ...e, unread: false }))
  } catch (e: any) {
    store.toast(e?.message ?? '操作失败', 'error')
  }
}

async function clearEvents() {
  try {
    await api.removeSubscriptionEvents(null)
    events.value = []
    store.toast('已清空更新动态', 'success')
  } catch (e: any) {
    store.toast(e?.message ?? '清空失败', 'error')
  }
}

function openEvent(event: EventRow) {
  const routeInfo = event.route ?? {}
  const work = routeInfo.workId || routeInfo.id
  if (work && store.siteMap.get(event.source)?.detail) {
    router.push({ name: 'work', params: { source: event.source, id: String(work) } })
  } else if (event.title) {
    router.push({ name: 'site', params: { key: event.source }, query: { keyword: event.title } })
  }
}

onMounted(() => {
  void load()
})
</script>

<template>
  <div class="page subs-page">
    <div class="page-head">
      <div>
        <h1 class="page-title">订阅</h1>
        <p class="sub">关注作者、频道、关键词或标签，有新内容时集中查看</p>
      </div>
      <div class="row gap-8 wrap">
        <button class="btn btn-outline" :disabled="checking" @click="checkNow">
          <Loader2 v-if="checking" class="spin" />
          <RefreshCw v-else /> 检查更新
        </button>
      </div>
    </div>

    <div v-if="errorText" class="error-banner">
      <AlertTriangle />
      <div class="grow">
        <div>{{ errorText }}</div>
        <button class="btn btn-outline btn-sm mt-8" @click="load">重试</button>
      </div>
    </div>

    <div v-if="loading" class="loading-block"><span class="spinner spinner-lg" /> 正在加载订阅…</div>

    <div v-else class="subs-layout">
      <!-- Left column: form + list -->
      <div class="stack gap-16">
        <section class="card card-pad">
          <div class="row gap-8 mb-12">
            <span class="sec-icon"><Plus /></span>
            <div>
              <h3 class="section-title">新增订阅</h3>
              <div class="faint" style="font-size: 12px; margin-top: 2px">输入作者名、频道地址、关键词或标签</div>
            </div>
          </div>

          <div v-if="sites.length === 0" class="info-banner">当前启用的站点中没有支持「更新订阅」的插件。</div>
          <form v-else class="stack" @submit.prevent="addSubscription">
            <div class="form-grid">
              <div class="field">
                <label>站点</label>
                <select class="select" :value="form.source" @change="setSource(($event.target as HTMLSelectElement).value)">
                  <option v-for="site in sites" :key="site.key" :value="site.key">{{ site.name }}</option>
                </select>
              </div>
              <div class="field">
                <label>订阅类型</label>
                <select v-model="form.dimension" class="select">
                  <option v-for="dim in activeSite?.dimensions ?? []" :key="dim.key" :value="dim.key">
                    {{ dim.label || dimensionLabel(dim.key) }}
                  </option>
                </select>
              </div>
            </div>
            <div class="field">
              <label>订阅目标（{{ selectedDimension?.label || dimensionLabel(form.dimension) || '关键词' }}）</label>
              <input v-model="form.input" class="input" placeholder="例如作者名、主页链接、频道 ID 或关键词…" spellcheck="false" />
            </div>
            <div class="field">
              <label>显示名称（可选）</label>
              <input v-model="form.label" class="input" placeholder="留空则使用站点返回的名称" spellcheck="false" />
            </div>
            <button type="submit" class="btn btn-primary" :disabled="saving || !form.input.trim()">
              <Loader2 v-if="saving" class="spin" />
              <Plus v-else /> 添加订阅
            </button>
          </form>
        </section>

        <section>
          <div class="row-between mb-12">
            <h3 class="section-title">我的订阅 <span class="faint" style="font-weight: 500; font-size: 13px">· {{ targets.length }}</span></h3>
          </div>
          <div v-if="targets.length === 0" class="card">
            <EmptyState :icon="Rss" title="还没有订阅" desc="在上方选择站点与类型，添加你关注的作者、频道或关键词。" />
          </div>
          <div v-else class="stack gap-8">
            <div v-for="row in targets" :key="row.id" class="target-row card">
              <SiteAvatar :name="siteName(row.source)" :color="store.siteMap.get(row.source)?.color" size="md" :site-key="row.source" />
              <div class="grow" style="min-width: 0">
                <div class="row gap-8 wrap">
                  <b class="ellipsis" style="max-width: 100%">{{ row.label || row.target }}</b>
                  <span class="badge badge-soft">{{ dimensionLabel(row.dimension) }}</span>
                  <span v-if="row.baseline" class="badge badge-ok">已建立基线</span>
                  <span v-if="row.error" class="badge badge-danger"><AlertTriangle style="width: 11px; height: 11px" /> {{ row.error }}</span>
                </div>
                <div class="target-sub ellipsis">
                  {{ siteName(row.source) }} · {{ row.target }}
                  <template v-if="row.lastSuccess"> · 上次检查 {{ formatDateTime(row.lastSuccess) }}</template>
                </div>
              </div>
              <span class="target-bell" :title="row.notify ? '已开启通知' : '未开启通知'">
                <Bell v-if="row.notify" /><BellOff v-else />
              </span>
              <button class="btn-icon" title="取消订阅" @click="removeTarget(row)"><Trash2 /></button>
            </div>
          </div>
        </section>
      </div>

      <!-- Right column: updates -->
      <section class="updates card">
        <div class="updates-head">
          <div>
            <h3 class="section-title">更新动态</h3>
            <div class="faint" style="font-size: 12px; margin-top: 2px">
              {{ events.length }} 条记录<template v-if="unreadCount > 0"> · {{ unreadCount }} 条未读</template>
            </div>
          </div>
          <div class="row gap-6">
            <button class="btn btn-ghost btn-sm" :disabled="unreadCount === 0" @click="markAllRead"><Check /> 全部已读</button>
            <button class="btn btn-ghost btn-sm" :disabled="events.length === 0" @click="clearEvents"><Trash2 /> 清空</button>
          </div>
        </div>
        <div v-if="events.length === 0" class="updates-empty">
          <div class="empty-icon"><Rss /></div>
          <div class="empty-title">暂无更新</div>
          <div class="empty-desc">添加订阅后点击「检查更新」，新作品与新章节会显示在这里。</div>
        </div>
        <div v-else class="event-list">
          <button v-for="event in events" :key="event.key" class="event-row" :class="{ unread: event.unread }" @click="openEvent(event)">
            <span class="event-dot" />
            <div class="grow" style="min-width: 0">
              <div class="event-title line-clamp-2">{{ event.title }}</div>
              <div class="event-meta">
                <SiteAvatar :name="siteName(event.source)" :color="store.siteMap.get(event.source)?.color" size="sm" :site-key="event.source" />
                <span>{{ siteName(event.source) }}</span>
                <span>·</span>
                <span>{{ formatDateTime(event.createdAt) }}</span>
                <span v-if="event.route?.kind && event.route.kind !== 'work'" class="badge badge-muted">{{ event.route.kind }}</span>
              </div>
            </div>
            <ChevronRight class="event-arrow" />
          </button>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.subs-page {
  padding-top: 14px;
}
.subs-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.05fr) minmax(0, 0.95fr);
  gap: 18px;
  align-items: start;
}
.sec-icon {
  width: 34px;
  height: 34px;
  border-radius: 11px;
  background: var(--accent-soft);
  color: var(--accent);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.sec-icon svg {
  width: 17px;
  height: 17px;
}
.form-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 12px;
}
.target-row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 14px;
  border-radius: 16px;
  min-width: 0;
}
.target-row b {
  font-size: 13.5px;
}
.target-sub {
  margin-top: 4px;
  font-size: 11.5px;
  color: var(--text-3);
}
.target-bell {
  color: var(--text-3);
  display: inline-flex;
  flex-shrink: 0;
}
.target-bell svg {
  width: 15px;
  height: 15px;
}
.updates {
  border-radius: 22px;
  overflow: hidden;
  position: sticky;
  top: 0;
}
.updates-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 18px 18px 14px;
  border-bottom: 1px solid var(--border);
  flex-wrap: wrap;
}
.updates-empty {
  padding: 54px 24px;
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  gap: 8px;
}
.updates-empty .empty-icon {
  width: 56px;
  height: 56px;
  border-radius: 18px;
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
  margin-bottom: 4px;
}
.updates-empty .empty-icon svg {
  width: 25px;
  height: 25px;
}
.updates-empty .empty-title {
  font-size: 15px;
  font-weight: 700;
}
.updates-empty .empty-desc {
  font-size: 12.5px;
  color: var(--text-3);
  max-width: 300px;
  line-height: 1.6;
}
.event-list {
  max-height: 640px;
  overflow-y: auto;
  padding: 8px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.event-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 10px;
  border-radius: 13px;
  text-align: left;
  transition: background 0.15s;
}
.event-row:hover {
  background: var(--hover);
}
.event-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: transparent;
  flex-shrink: 0;
}
.event-row.unread .event-dot {
  background: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-soft);
}
.event-title {
  font-size: 13px;
  font-weight: 650;
  line-height: 1.45;
}
.event-row.unread .event-title {
  color: var(--text);
}
.event-row:not(.unread) .event-title {
  color: var(--text-2);
}
.event-meta {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  color: var(--text-3);
  margin-top: 4px;
  flex-wrap: wrap;
}
.event-arrow {
  width: 15px;
  height: 15px;
  color: var(--text-3);
  opacity: 0.5;
  flex-shrink: 0;
}
.spin {
  animation: spin 0.8s linear infinite;
}
@media (max-width: 1100px) {
  .subs-layout {
    grid-template-columns: 1fr;
  }
  .updates {
    position: static;
  }
}
</style>
