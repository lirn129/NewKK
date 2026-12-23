<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  ChevronRight,
  Cookie,
  LogIn,
  LogOut,
  Loader2,
  Search,
  Settings2,
  ShieldCheck,
  SlidersHorizontal,
} from 'lucide-vue-next'
import { api, type OptionSpec, type SiteInfo, type SiteManifest } from '../api'
import EmptyState from '../components/EmptyState.vue'
import Modal from '../components/Modal.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import { useAppStore } from '../store'
import { categoryLabel, TYPE_LABELS } from '../utils'

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const query = ref('')
const statusFilter = ref<'all' | 'enabled' | 'disabled'>('all')
const categoryFilter = ref('all')
const typeFilter = ref('all')
const busyKey = ref('')

const settingsOpen = ref(false)
const settingsSite = ref<SiteInfo | null>(null)
const settingsManifest = ref<SiteManifest | null>(null)
const settingsLoading = ref(false)
const settingsSaving = ref(false)
const settingsValues = reactive<Record<string, any>>({})
const settingsInitial = reactive<Record<string, any>>({})
const settingsError = ref('')

const account = ref<{ loggedIn: boolean; name: string; configured: boolean } | null>(null)
const accountValues = reactive<Record<string, string>>({})
const accountBusy = ref(false)
const accountError = ref('')

const allSites = computed(() => store.sources.filter((s) => !s.unavailable))

const categories = computed(() => {
  const set = new Set<string>()
  for (const s of allSites.value) if (s.category) set.add(s.category)
  return Array.from(set)
})

const types = computed(() => {
  const set = new Set<string>()
  for (const s of allSites.value) if (s.type) set.add(s.type)
  return Array.from(set)
})

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  return allSites.value.filter((site) => {
    const enabled = site.enabled !== false
    if (statusFilter.value === 'enabled' && !enabled) return false
    if (statusFilter.value === 'disabled' && enabled) return false
    if (categoryFilter.value !== 'all' && site.category !== categoryFilter.value) return false
    if (typeFilter.value !== 'all' && site.type !== typeFilter.value) return false
    if (!q) return true
    return `${site.name ?? ''} ${site.key} ${site.description ?? ''}`.toLowerCase().includes(q)
  })
})

const enabledCount = computed(() => allSites.value.filter((s) => s.enabled !== false).length)

async function toggleSite(site: SiteInfo) {
  busyKey.value = site.key
  try {
    const next = !(site.enabled !== false)
    await api.setPluginEnabled(site.key, next)
    site.enabled = next
    store.toast(next ? `已启用 ${site.name}` : `已停用 ${site.name}`, 'success')
    await store.refreshSites()
  } catch (e: any) {
    store.toast(e?.message ?? '操作失败', 'error')
  } finally {
    busyKey.value = ''
  }
}

async function moveSite(site: SiteInfo, dir: -1 | 1) {
  const list = allSites.value
  const index = list.findIndex((s) => s.key === site.key)
  const target = list[index + dir]
  if (index < 0 || !target) return
  busyKey.value = site.key
  try {
    await api.movePlugin(site.key, target.key, dir > 0)
    await store.refreshSites()
  } catch (e: any) {
    store.toast(e?.message ?? '调整顺序失败', 'error')
  } finally {
    busyKey.value = ''
  }
}

async function openSettings(site: SiteInfo) {
  settingsSite.value = site
  settingsOpen.value = true
  settingsLoading.value = true
  settingsError.value = ''
  settingsManifest.value = null
  account.value = null
  accountError.value = ''
  for (const key of Object.keys(settingsValues)) delete settingsValues[key]
  for (const key of Object.keys(settingsInitial)) delete settingsInitial[key]
  for (const key of Object.keys(accountValues)) delete accountValues[key]
  try {
    const [manifest, options] = await Promise.all([api.siteManifest(site.key), api.sourceOptions(site.key).catch(() => ({ values: {} }))])
    settingsManifest.value = manifest
    for (const spec of manifest.settings ?? []) {
      const current = (options as any)?.values?.[spec.key]
      const value = current !== undefined ? current : spec.default ?? (spec.type === 'switch' ? false : spec.type === 'select' ? (spec.values ?? [])[0]?.value ?? '' : '')
      settingsValues[spec.key] = value
      settingsInitial[spec.key] = JSON.stringify(value)
    }
    if (manifest.account && (site.accountRequired || site.accountStatus || manifest.account.fields?.length)) {
      try {
        account.value = await api.siteAccount(site.key)
      } catch {
        account.value = null
      }
    }
  } catch (e: any) {
    settingsError.value = e?.message ?? '读取站点设置失败'
  } finally {
    settingsLoading.value = false
  }
}

function valueOptions(spec: OptionSpec) {
  return spec.values ?? spec.options ?? []
}

function setSwitch(spec: OptionSpec, value: boolean) {
  settingsValues[spec.key] = value
}

function handleSelect(spec: OptionSpec, event: Event) {
  settingsValues[spec.key] = (event.target as HTMLSelectElement).value
}

function handleText(spec: OptionSpec, event: Event) {
  settingsValues[spec.key] = (event.target as HTMLInputElement | HTMLTextAreaElement).value
}

async function saveSettings() {
  const site = settingsSite.value
  const manifest = settingsManifest.value
  if (!site || !manifest) return
  settingsSaving.value = true
  settingsError.value = ''
  try {
    let changed = 0
    for (const spec of manifest.settings ?? []) {
      const value = settingsValues[spec.key]
      if (JSON.stringify(value) === settingsInitial[spec.key]) continue
      if (spec.type === 'password' && !String(value ?? '').trim()) continue
      await api.setSourceOption(site.key, spec.key, value)
      settingsInitial[spec.key] = JSON.stringify(value)
      changed++
    }
    store.toast(changed > 0 ? `已保存 ${changed} 项设置` : '设置未变化', changed > 0 ? 'success' : 'info')
    if (changed > 0) {
      settingsOpen.value = false
    }
  } catch (e: any) {
    settingsError.value = e?.message ?? '保存失败'
  } finally {
    settingsSaving.value = false
  }
}

async function submitAccount() {
  const site = settingsSite.value
  const spec = settingsManifest.value?.account
  if (!site || !spec) return
  const values: Record<string, string> = {}
  for (const field of spec.fields ?? []) {
    const value = accountValues[field.key]
    if (value && value.trim()) values[field.key] = value
  }
  if (Object.keys(values).length === 0) {
    accountError.value = '请填写登录信息'
    return
  }
  accountBusy.value = true
  accountError.value = ''
  try {
    account.value = await api.signIn(site.key, values)
    if (account.value.loggedIn) {
      store.toast(`已登录 ${account.value.name || site.name}`, 'success')
      for (const key of Object.keys(accountValues)) delete accountValues[key]
    } else {
      accountError.value = '登录未成功，请检查凭据'
    }
  } catch (e: any) {
    accountError.value = e?.message ?? '登录失败'
  } finally {
    accountBusy.value = false
  }
}

async function logoutAccount() {
  const site = settingsSite.value
  if (!site) return
  accountBusy.value = true
  try {
    await api.signOut(site.key)
    account.value = { loggedIn: false, name: '', configured: false }
    store.toast('已退出登录', 'success')
  } catch (e: any) {
    accountError.value = e?.message ?? '退出失败'
  } finally {
    accountBusy.value = false
  }
}

async function clearCookies() {
  const site = settingsSite.value
  if (!site) return
  try {
    await api.clearSiteCookies(site.key)
    store.toast('已清除该站点的 Cookie 会话', 'success')
  } catch (e: any) {
    store.toast(e?.message ?? '清除失败', 'error')
  }
}

onMounted(async () => {
  if (store.sources.length === 0) await store.refreshSites()
  const preselect = typeof route.query.site === 'string' ? store.siteMap.get(route.query.site) : undefined
  if (preselect) void openSettings(preselect)
})
</script>

<template>
  <div class="page sites-page">
    <div class="page-head">
      <div>
        <h1 class="page-title">站点管理</h1>
        <p class="sub">共 {{ allSites.length }} 个内置站点插件 · {{ enabledCount }} 个已启用 · 调整顺序会影响发现与搜索的默认排序</p>
      </div>
    </div>

    <div class="sites-toolbar card">
      <div class="search-box" style="flex: 1; min-width: 220px">
        <Search />
        <input v-model="query" class="input" placeholder="搜索站点名称、标识或简介…" spellcheck="false" />
      </div>
      <div class="seg">
        <button :class="{ active: statusFilter === 'all' }" @click="statusFilter = 'all'">全部 {{ allSites.length }}</button>
        <button :class="{ active: statusFilter === 'enabled' }" @click="statusFilter = 'enabled'">已启用 {{ enabledCount }}</button>
        <button :class="{ active: statusFilter === 'disabled' }" @click="statusFilter = 'disabled'">已停用 {{ allSites.length - enabledCount }}</button>
      </div>
      <select v-model="categoryFilter" class="select" style="width: 130px">
        <option value="all">全部分类</option>
        <option v-for="cat in categories" :key="cat" :value="cat">{{ categoryLabel(cat) }}</option>
      </select>
      <select v-model="typeFilter" class="select" style="width: 130px">
        <option value="all">全部类型</option>
        <option v-for="type in types" :key="type" :value="type">{{ TYPE_LABELS[type] ?? type }}</option>
      </select>
    </div>

    <div v-if="filtered.length === 0" class="card mt-16">
      <EmptyState :icon="SlidersHorizontal" title="没有匹配的站点" desc="试试调整筛选条件或搜索关键词。">
        <button class="btn btn-outline" @click="query = ''; statusFilter = 'all'; categoryFilter = 'all'; typeFilter = 'all'">重置筛选</button>
      </EmptyState>
    </div>

    <div v-else class="site-admin-grid mt-16">
      <div v-for="site in filtered" :key="site.key" class="site-admin card" :class="{ disabled: site.enabled === false }">
        <div class="sa-main">
          <SiteAvatar :name="site.name" :color="site.color" size="lg" :site-key="site.key" />
          <div class="grow" style="min-width: 0">
            <div class="row gap-8 wrap">
              <h3 class="ellipsis">{{ site.name || site.key }}</h3>
              <span class="badge badge-soft">{{ categoryLabel(site.category) }}</span>
              <span class="badge badge-muted">{{ TYPE_LABELS[site.type ?? ''] ?? site.type }}</span>
              <span v-if="site.accountRequired" class="badge badge-warn">需登录</span>
              <span v-if="site.rankingOnly" class="badge badge-muted">仅榜单</span>
              <span v-if="site.reverseOnly" class="badge badge-muted">图片反搜</span>
            </div>
            <p class="sa-desc line-clamp-2">{{ site.description || '暂无简介' }}</p>
            <div class="sa-caps">
              <span v-if="site.feed">列表</span>
              <span v-if="site.search">搜索</span>
              <span v-if="site.nativeVideo">原生视频</span>
              <span v-if="site.subscription">订阅</span>
              <span v-if="site.reverse">反搜</span>
              <span v-if="site.rankings">榜单</span>
              <span class="sa-key">{{ site.key }}</span>
            </div>
          </div>
        </div>

        <div class="sa-actions">
          <div class="sa-order">
            <button class="btn-icon" title="上移" :disabled="busyKey === site.key" @click="moveSite(site, -1)"><ArrowUp /></button>
            <button class="btn-icon" title="下移" :disabled="busyKey === site.key" @click="moveSite(site, 1)"><ArrowDown /></button>
          </div>
          <button class="btn btn-outline btn-sm" @click="openSettings(site)"><Settings2 /> 设置</button>
          <button v-if="site.feed || site.detail || site.rankings" class="btn btn-ghost btn-sm" @click="router.push({ name: 'site', params: { key: site.key } })">
            进入 <ChevronRight />
          </button>
          <button class="switch" :class="{ on: site.enabled !== false }" :disabled="busyKey === site.key" :title="site.enabled !== false ? '点击停用' : '点击启用'" @click="toggleSite(site)" />
        </div>
      </div>
    </div>

    <!-- Site settings modal -->
    <Modal v-model="settingsOpen" :title="`${settingsSite?.name ?? ''} 设置`" :subtitle="settingsSite?.description" width="560px">
      <div v-if="settingsLoading" class="loading-block" style="padding: 36px"><span class="spinner" /> 读取站点配置…</div>
      <template v-else>
        <div v-if="settingsError" class="error-banner"><AlertTriangle /> <span>{{ settingsError }}</span></div>

        <!-- account -->
        <section v-if="settingsManifest?.account" class="setting-block">
          <div class="sb-head">
            <h4>站点账号</h4>
            <span v-if="account?.loggedIn" class="badge badge-ok"><CheckCircle2 style="width: 11px; height: 11px" /> 已登录 {{ account.name || '' }}</span>
            <span v-else-if="account" class="badge badge-muted">未登录</span>
          </div>
          <p class="field-hint">{{ settingsManifest.account.hint || '登录信息仅保存在本机，用于访问需要登录的内容。' }}</p>
          <div v-if="account?.loggedIn" class="row gap-8 mt-8">
            <button class="btn btn-danger btn-sm" :disabled="accountBusy" @click="logoutAccount"><LogOut /> 退出登录</button>
          </div>
          <form v-else-if="settingsManifest.account.fields?.length" class="stack mt-8" @submit.prevent="submitAccount">
            <div v-if="accountError" class="error-banner"><AlertTriangle /> <span>{{ accountError }}</span></div>
            <div v-for="field in settingsManifest.account.fields" :key="field.key" class="field">
              <label>{{ field.label || field.key }}</label>
              <textarea
                v-if="field.multiline || settingsManifest.account.type === 'cookies' || settingsManifest.account.type === 'session'"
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
            <button type="submit" class="btn btn-primary btn-sm" :disabled="accountBusy">
              <Loader2 v-if="accountBusy" class="spin" /> <LogIn v-else /> 登录
            </button>
          </form>
          <div v-else class="info-banner mt-8"><AlertTriangle /> 该站点未声明账号表单字段。若需要登录，请尝试在站点页面访问原站。</div>
        </section>

        <!-- plugin settings -->
        <section v-if="(settingsManifest?.settings?.length ?? 0) > 0" class="setting-block">
          <div class="sb-head"><h4>插件选项</h4></div>
          <div class="stack mt-8">
            <div v-for="spec in settingsManifest?.settings ?? []" :key="spec.key" class="setting-field">
              <template v-if="spec.type === 'switch'">
                <div class="row-between">
                  <div>
                    <div class="sf-label">{{ spec.label }}</div>
                    <div v-if="spec.placeholder" class="field-hint">{{ spec.placeholder }}</div>
                  </div>
                  <button class="switch" :class="{ on: settingsValues[spec.key] === true }" @click="setSwitch(spec, !(settingsValues[spec.key] === true))" />
                </div>
              </template>
              <template v-else-if="spec.type === 'select'">
                <label class="sf-label">{{ spec.label }}</label>
                <select class="select" :value="settingsValues[spec.key]" @change="handleSelect(spec, $event)">
                  <option v-for="opt in valueOptions(spec)" :key="String(opt.value)" :value="opt.value">{{ opt.label }}</option>
                </select>
              </template>
              <template v-else>
                <label class="sf-label">{{ spec.label }}</label>
                <textarea
                  v-if="spec.type === 'password' || spec.placeholder?.toLowerCase().includes('json')"
                  class="textarea"
                  style="min-height: 76px"
                  :value="settingsValues[spec.key]"
                  :placeholder="spec.placeholder || (spec.type === 'password' ? '已保存的凭据不会显示，留空保持不变' : '')"
                  spellcheck="false"
                  @input="handleText(spec, $event)"
                />
                <input
                  v-else
                  class="input"
                  :type="spec.type === 'number' ? 'number' : 'text'"
                  :value="settingsValues[spec.key]"
                  :placeholder="spec.placeholder || ''"
                  spellcheck="false"
                  @input="handleText(spec, $event)"
                />
              </template>
            </div>
          </div>
        </section>

        <section v-if="!settingsManifest?.account && (settingsManifest?.settings?.length ?? 0) === 0" class="setting-block">
          <div class="info-banner"><ShieldCheck /> 该站点没有可配置的插件选项或账号表单，即开即用。</div>
        </section>

        <!-- cookies -->
        <section class="setting-block cookie-block">
          <div class="row-between">
            <div>
              <h4>站点会话</h4>
              <p class="field-hint" style="margin-top: 4px">清除该站点的 Cookie 与登录会话（原生 Cookie 罐），不会删除本地收藏与进度。</p>
            </div>
            <button class="btn btn-outline btn-sm" @click="clearCookies"><Cookie /> 清除 Cookie</button>
          </div>
        </section>
      </template>
      <template #footer>
        <button class="btn btn-ghost" @click="settingsOpen = false">关闭</button>
        <button
          v-if="(settingsManifest?.settings?.length ?? 0) > 0"
          class="btn btn-primary"
          :disabled="settingsSaving || settingsLoading"
          @click="saveSettings"
        >
          <Loader2 v-if="settingsSaving" class="spin" /> 保存设置
        </button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.sites-page {
  padding-top: 14px;
}
.sites-toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  padding: 14px 16px;
  border-radius: 18px;
}
.site-admin-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(420px, 1fr));
  gap: 12px;
}
.site-admin {
  padding: 14px 16px;
  border-radius: 19px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  transition: opacity 0.2s, border-color 0.2s;
  min-width: 0;
}
.site-admin.disabled {
  opacity: 0.62;
}
.site-admin.disabled .sa-main {
  filter: grayscale(0.35);
}
.sa-main {
  display: flex;
  align-items: flex-start;
  gap: 13px;
  min-width: 0;
}
.sa-main h3 {
  font-size: 15.5px;
  font-weight: 750;
  letter-spacing: -0.015em;
}
.sa-desc {
  margin-top: 6px;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-2);
}
.sa-caps {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  margin-top: 8px;
  font-size: 10.5px;
  font-weight: 600;
  color: var(--text-3);
}
.sa-caps span:not(.sa-key) {
  padding: 2px 7px;
  border-radius: 6px;
  background: var(--hover);
}
.sa-caps .sa-key {
  font-family: ui-monospace, monospace;
  opacity: 0.7;
  margin-left: auto;
}
.sa-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  padding-top: 11px;
  border-top: 1px solid var(--border);
  flex-wrap: wrap;
}
.sa-order {
  display: flex;
  align-items: center;
  gap: 2px;
  margin-right: auto;
}
.sa-order .btn-icon {
  width: 32px;
  height: 32px;
}
.sa-actions .switch {
  margin-left: 4px;
}
.setting-block {
  padding-bottom: 16px;
  border-bottom: 1px solid var(--border);
}
.setting-block:last-of-type {
  border-bottom: none;
  padding-bottom: 0;
}
.sb-head {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
.sb-head h4,
.cookie-block h4 {
  margin: 0;
  font-size: 14px;
  font-weight: 700;
}
.setting-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.sf-label {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-2);
}
.cookie-block {
  background: var(--hover);
  border-radius: 14px;
  padding: 14px;
  border: none;
}
.spin {
  animation: spin 0.8s linear infinite;
}
@media (max-width: 760px) {
  .site-admin-grid {
    grid-template-columns: 1fr;
  }
}
</style>
