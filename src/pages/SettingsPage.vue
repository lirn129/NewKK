<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { open } from '@tauri-apps/plugin-dialog'
import {
  AlertTriangle,
  BookOpen,
  Check,
  DatabaseBackup,
  Download,
  ExternalLink,
  FolderOpen,
  HardDrive,
  Info,
  Languages,
  Loader2,
  Monitor,
  Moon,
  Palette,
  RefreshCw,
  RotateCcw,
  Search as SearchIcon,
  Shield,
  ShieldCheck,
  Sparkles,
  Sun,
  Trash2,
  Wifi,
} from 'lucide-vue-next'
import { api, openExternal, type StorageUsage } from '../api'
import Modal from '../components/Modal.vue'
import ToggleSwitch from '../components/ToggleSwitch.vue'
import { useAppStore } from '../store'
import { LANGUAGE_NAMES } from '../i18n'
import { formatBytes } from '../utils'

const store = useAppStore()
const router = useRouter()

const sections = [
  { key: 'appearance', label: '外观', icon: Palette, desc: '主题、强调色与界面布局' },
  { key: 'reading', label: '阅读与播放', icon: BookOpen, desc: '漫画、小说与视频默认行为' },
  { key: 'privacy', label: '隐私与屏蔽', icon: Shield, desc: '封面模糊与内容过滤规则' },
  { key: 'downloads', label: '下载', icon: Download, desc: '保存位置与并发调度' },
  { key: 'network', label: '网络', icon: Wifi, desc: '域名解析与站点请求' },
  { key: 'dictionary', label: '翻译与词包', icon: Languages, desc: '标签翻译词包管理' },
  { key: 'backup', label: '备份与恢复', icon: DatabaseBackup, desc: '导出或恢复 .parkbak 备份' },
  { key: 'storage', label: '存储空间', icon: HardDrive, desc: '缓存、数据库与清理' },
  { key: 'about', label: '关于', icon: Info, desc: '版本信息与使用说明' },
] as const

const activeSection = ref<(typeof sections)[number]['key']>('appearance')

const themes = [
  { key: 'dark', label: '深色', icon: Moon },
  { key: 'light', label: '浅色', icon: Sun },
  { key: 'system', label: '跟随系统', icon: Monitor },
]
const accents = [
  { key: 'coral', label: '珊瑚', color: '#ff6b5e' },
  { key: 'violet', label: '星紫', color: '#8b7bff' },
  { key: 'rose', label: '玫瑰', color: '#ff5fa2' },
  { key: 'amber', label: '琥珀', color: '#f7a63b' },
  { key: 'emerald', label: '翡翠', color: '#2ed3a6' },
  { key: 'sky', label: '天青', color: '#4aa8ff' },
]
const readerModes = [
  { value: 0, label: '条漫滚动', desc: '上下连续滚动，适合长条漫与图集' },
  { value: 1, label: '单页翻页', desc: '一次显示一页，左右点击或方向键翻页' },
  { value: 2, label: '双页', desc: '一次显示两页，从左到右翻页' },
  { value: 3, label: '双页 · 日漫', desc: '一次显示两页，从右到左翻页' },
]
const novelThemes = [
  { key: 'paper', label: '纸张', color: '#f3ead8' },
  { key: 'white', label: '白色', color: '#ffffff' },
  { key: 'green', label: '护眼绿', color: '#cfe5d2' },
  { key: 'dark', label: '夜间', color: '#14161f' },
  { key: 'system', label: '跟随系统', color: 'linear-gradient(135deg,#fff 50%,#14161f 50%)' },
]
const speeds = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2]
const gridChoices = [
  { value: 0, label: '自动' },
  { value: 4, label: '4 列' },
  { value: 5, label: '5 列' },
  { value: 6, label: '6 列' },
  { value: 3, label: '3 列' },
  { value: 2, label: '2 列' },
]

// block tags
const newBlockTag = ref('')
const blockedTags = computed<string[]>(() => (Array.isArray(store.settings.blockedTags) ? store.settings.blockedTags : []))

async function addBlockTag() {
  const value = newBlockTag.value.trim()
  if (!value) return
  if (blockedTags.value.includes(value)) {
    store.toast('该规则已存在', 'info')
    return
  }
  newBlockTag.value = ''
  await store.updateSettings({ blockedTags: [...blockedTags.value, value] }).catch(() => undefined)
}

async function removeBlockTag(tag: string) {
  const next = blockedTags.value.filter((t) => t !== tag)
  const aliases = { ...(store.settings.blockedTagAliases ?? {}) }
  delete aliases[tag]
  await store.updateSettings({ blockedTags: next, blockedTagAliases: aliases }).catch(() => undefined)
}

// download directory
async function chooseDownloadDir() {
  let selected: string | null = null
  try {
    const picked = await open({ directory: true, multiple: false, title: '选择下载保存目录' })
    selected = typeof picked === 'string' && picked ? picked : null
  } catch (e: any) {
    store.toast(e?.message ?? '无法打开目录选择器', 'error')
    return
  }
  if (!selected) return
  try {
    await store.updateSettings({ downloadDirectory: selected })
    store.toast('下载目录已更新，新任务将保存到该目录', 'success')
  } catch {
    /* updateSettings already reports the validation error */
  }
}

async function resetDownloadDir() {
  try {
    await store.updateSettings({ downloadDirectory: '' })
    store.toast('已恢复默认下载目录', 'success')
  } catch {
    /* ignore */
  }
}

// dictionary
const installedDicts = ref<{ source: string; locale: string }[]>([])
const officialDicts = ref<{ source: string; locale: string; version?: string }[]>([])
const dictLoading = ref(false)
const officialLoading = ref(false)
const officialError = ref('')
const dictBusy = ref('')
const dictFilter = ref('')

const filteredOfficial = computed(() => {
  const q = dictFilter.value.trim().toLowerCase()
  const installedKeys = new Set(installedDicts.value.map((d) => `${d.source}:${d.locale}`))
  return officialDicts.value
    .filter((d) => !q || `${d.source} ${d.locale}`.toLowerCase().includes(q))
    .map((d) => ({ ...d, installed: installedKeys.has(`${d.source}:${d.locale}`) }))
})

function localeLabel(locale: string) {
  return LANGUAGE_NAMES.find((l) => l.id === locale)?.name ?? locale
}

function sourceLabel(key: string) {
  return store.siteMap.get(key)?.name ?? key
}

async function loadDictionaries() {
  dictLoading.value = true
  try {
    installedDicts.value = (await api.dictionaryInventory()) ?? []
  } catch {
    installedDicts.value = []
  } finally {
    dictLoading.value = false
  }
}

async function loadOfficial() {
  officialLoading.value = true
  officialError.value = ''
  try {
    officialDicts.value = (await api.officialDictionaries()) ?? []
  } catch (e: any) {
    officialError.value = e?.message ?? '获取在线词包列表失败，请检查网络连接'
  } finally {
    officialLoading.value = false
  }
}

async function installOfficial(pack: { source: string; locale: string }) {
  dictBusy.value = `${pack.source}:${pack.locale}`
  try {
    await api.installOfficialDictionary(pack.source, pack.locale)
    store.toast('词包已安装', 'success')
    await loadDictionaries()
  } catch (e: any) {
    store.toast(e?.message ?? '安装词包失败', 'error')
  } finally {
    dictBusy.value = ''
  }
}

async function removeDict(pack: { source: string; locale: string }) {
  dictBusy.value = `${pack.source}:${pack.locale}`
  try {
    await api.removeDictionary(pack.source, pack.locale)
    store.toast('词包已移除', 'success')
    await loadDictionaries()
  } catch (e: any) {
    store.toast(e?.message ?? '移除失败', 'error')
  } finally {
    dictBusy.value = ''
  }
}

// backup
const backupPassword = ref('')
const backupWithCredentials = ref(false)
const backupBusy = ref(false)
const lastBackup = ref('')
const restoreOpen = ref(false)
const restoreFile = ref('')
const restorePassword = ref('')
const restoreBusy = ref(false)
const restoreError = ref('')

async function createBackup() {
  if (backupWithCredentials.value && !backupPassword.value) {
    store.toast('包含登录凭据的备份必须设置密码', 'error')
    return
  }
  backupBusy.value = true
  try {
    const result = await api.backupCreate(backupPassword.value || undefined, backupWithCredentials.value)
    lastBackup.value = result.file
    store.toast('备份已保存', 'success')
    backupPassword.value = ''
  } catch (e: any) {
    store.toast(e?.message ?? '创建备份失败', 'error')
  } finally {
    backupBusy.value = false
  }
}

async function pickRestoreFile() {
  try {
    const selected = await open({
      multiple: false,
      title: '选择备份文件',
      filters: [{ name: 'NewKK 备份', extensions: ['parkbak', 'zip', 'bak'] }],
    })
    if (typeof selected === 'string' && selected) {
      restoreFile.value = selected
      restorePassword.value = ''
      restoreError.value = ''
      restoreOpen.value = true
    }
  } catch (e: any) {
    store.toast(e?.message ?? '无法打开文件选择器', 'error')
  }
}

async function confirmRestore() {
  if (!restoreFile.value) return
  restoreBusy.value = true
  restoreError.value = ''
  try {
    const sources = await api.backupRestore(restoreFile.value, restorePassword.value || undefined)
    restoreOpen.value = false
    store.toast(`恢复完成${sources.length ? `，${sources.length} 个站点需要重新验证` : ''}`, 'success')
    await store.bootstrap()
  } catch (e: any) {
    restoreError.value = e?.message ?? '恢复备份失败：密码错误或文件无效'
  } finally {
    restoreBusy.value = false
  }
}

// storage
const usage = ref<StorageUsage | null>(null)
const usageLoading = ref(false)
const prefix = computed(() => store.boot?.supportDir ?? '')

async function loadUsage() {
  usageLoading.value = true
  try {
    usage.value = await api.storageUsage()
  } catch (e: any) {
    store.toast(e?.message ?? '读取存储空间失败', 'error')
  } finally {
    usageLoading.value = false
  }
}

async function clearCache() {
  try {
    await api.clearCache(true)
    store.toast('缓存已清理', 'success')
    await loadUsage()
  } catch (e: any) {
    store.toast(e?.message ?? '清理失败', 'error')
  }
}

async function deleteReadDownloads() {
  try {
    const count = await api.deleteReadDownloads()
    store.toast(count > 0 ? `已清理 ${count} 个已读下载` : '没有可清理的已读下载', 'info')
    await loadUsage()
  } catch (e: any) {
    store.toast(e?.message ?? '清理失败', 'error')
  }
}

async function openDir(kind: 'support' | 'cache' | 'backups' | 'downloads') {
  try {
    let base: string | undefined
    if (kind === 'downloads') {
      base = (await api.downloadDirectory()).path
    } else {
      base = { support: store.boot?.supportDir, cache: store.boot?.cacheDir, backups: store.boot?.backupDir }[kind]
    }
    if (!base) return
    await api.openPath(base)
  } catch (e: any) {
    store.toast(e?.message ?? '无法打开目录', 'error')
  }
}

const storageRows = computed(() => {
  const u = usage.value
  if (!u) return []
  const downloads = Object.values(u.downloads ?? {}).reduce((sum, n) => sum + Number(n), 0)
  return [
    { label: '封面与图片缓存', bytes: u.homeCache, color: '#8b7bff' },
    { label: '媒体缓存', bytes: u.mediaCache, color: '#4aa8ff' },
    { label: '书库数据库', bytes: u.database, color: '#2ed3a6' },
    { label: '离线下载', bytes: downloads, color: '#ff6b5e' },
    { label: '备份文件', bytes: u.backups, color: '#f7a63b' },
  ]
})
const storageTotal = computed(() => storageRows.value.reduce((sum, row) => sum + row.bytes, 0))

function rangePercent(value: number, min: number, max: number) {
  return `${clampPct(((value - min) / (max - min)) * 100)}%`
}
function clampPct(value: number) {
  return Math.min(100, Math.max(0, value))
}

onMounted(() => {
  void loadDictionaries()
  void loadUsage()
})
</script>

<template>
  <div class="page settings-page">
    <div class="page-head">
      <div>
        <h1 class="page-title">设置</h1>
        <p class="sub">外观、阅读体验、隐私与本地数据都在这里管理</p>
      </div>
    </div>

    <div class="settings-layout">
      <aside class="settings-nav card">
        <button
          v-for="item in sections"
          :key="item.key"
          class="sn-item"
          :class="{ active: activeSection === item.key }"
          @click="activeSection = item.key; item.key === 'storage' && loadUsage()"
        >
          <span class="sn-icon"><component :is="item.icon" /></span>
          <span class="sn-text">
            <b>{{ item.label }}</b>
            <em>{{ item.desc }}</em>
          </span>
        </button>
      </aside>

      <div class="settings-content">
        <!-- APPEARANCE -->
        <template v-if="activeSection === 'appearance'">
          <section class="card card-pad">
            <h2 class="section-title">主题</h2>
            <p class="field-hint mt-8">选择界面明暗风格，也可跟随系统自动切换。</p>
            <div class="theme-cards mt-16">
              <button
                v-for="item in themes"
                :key="item.key"
                class="theme-card"
                :class="{ active: (store.settings.theme ?? 'dark') === item.key }"
                @click="store.updateSettings({ theme: item.key })"
              >
                <div class="tc-preview" :class="`prev-${item.key}`">
                  <div class="tc-side" />
                  <div class="tc-body">
                    <div class="tc-bar" />
                    <div class="tc-cards">
                      <div /><div /><div />
                    </div>
                  </div>
                </div>
                <div class="tc-label"><component :is="item.icon" /> {{ item.label }}</div>
                <span v-if="(store.settings.theme ?? 'dark') === item.key" class="tc-check"><Check /></span>
              </button>
            </div>
          </section>

          <section class="card card-pad">
            <h2 class="section-title">主题色</h2>
            <p class="field-hint mt-8">按钮、高亮与渐变会随主题色变化。</p>
            <div class="accent-row mt-16">
              <button
                v-for="item in accents"
                :key="item.key"
                class="accent-item"
                :class="{ active: (store.settings.accent ?? 'coral') === item.key }"
                @click="store.updateSettings({ accent: item.key })"
              >
                <span class="accent-dot" :style="{ background: item.color }"><Check v-if="(store.settings.accent ?? 'coral') === item.key" /></span>
                <span>{{ item.label }}</span>
              </button>
            </div>
          </section>

          <section class="card card-pad stack">
            <h2 class="section-title">界面与布局</h2>
            <div class="option-row">
              <div>
                <div class="or-title">界面语言</div>
                <div class="field-hint">部分内置文案会随语言切换，站点内容保持原文。</div>
              </div>
              <select class="select" style="width: 190px" :value="store.settings.language ?? 'zh-Hans'" @change="store.updateSettings({ language: ($event.target as HTMLSelectElement).value })">
                <option v-for="lang in LANGUAGE_NAMES" :key="lang.id" :value="lang.id">{{ lang.name }}</option>
              </select>
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">作品卡片列数</div>
                <div class="field-hint">调整网格密度；自动模式会随窗口宽度自适应。</div>
              </div>
              <div class="chips">
                <button
                  v-for="choice in gridChoices"
                  :key="choice.value"
                  class="chip chip-sm"
                  :class="{ active: Number(store.settings.gridColumns ?? 0) === choice.value }"
                  @click="store.updateSettings({ gridColumns: choice.value })"
                >
                  {{ choice.label }}
                </button>
              </div>
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">封面模糊</div>
                <div class="field-hint">在列表与详情中默认模糊封面，悬停时临时清晰，适合公共场合保护隐私。</div>
              </div>
              <ToggleSwitch :model-value="store.settings.blurCovers === true" @update:model-value="store.updateSettings({ blurCovers: $event })" />
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">默认收起侧栏</div>
                <div class="field-hint">以更紧凑的图标栏显示导航，为内容留出更多空间。</div>
              </div>
              <ToggleSwitch :model-value="store.settings.sidebarCollapsed === true" @update:model-value="store.updateSettings({ sidebarCollapsed: $event })" />
            </div>
          </section>
        </template>

        <!-- READING -->
        <template v-else-if="activeSection === 'reading'">
          <section class="card card-pad">
            <h2 class="section-title">漫画与图集阅读</h2>
            <p class="field-hint mt-8">默认阅读模式，可在阅读页顶部工具栏随时切换。</p>
            <div class="mode-grid mt-16">
              <button
                v-for="mode in readerModes"
                :key="mode.value"
                class="mode-card"
                :class="{ active: Number(store.settings.readerMode ?? 0) === mode.value }"
                @click="store.updateSettings({ readerMode: mode.value })"
              >
                <b>{{ mode.label }}</b>
                <span>{{ mode.desc }}</span>
              </button>
            </div>
            <div class="option-row mt-16">
              <div>
                <div class="or-title">自动裁剪白边</div>
                <div class="field-hint">读取时裁去页面周围空白，条漫模式下更紧凑。可在阅读页用 C 键临时切换。</div>
              </div>
              <ToggleSwitch :model-value="store.settings.readerCrop === true" @update:model-value="store.updateSettings({ readerCrop: $event })" />
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">预加载页数</div>
                <div class="field-hint">当前页前后预加载的页数，减少翻页等待；网络较慢时可调低。</div>
              </div>
              <div class="range-field">
                <input
                  class="range"
                  type="range"
                  min="0"
                  max="8"
                  step="1"
                  :value="Number(store.settings.preloadPages ?? 3)"
                  :style="{ '--pct': rangePercent(Number(store.settings.preloadPages ?? 3), 0, 8) }"
                  @change="store.updateSettings({ preloadPages: Number(($event.target as HTMLInputElement).value) })"
                />
                <span class="range-val">{{ store.settings.preloadPages ?? 3 }} 页</span>
              </div>
            </div>
          </section>

          <section class="card card-pad">
            <h2 class="section-title">小说阅读</h2>
            <div class="option-row mt-16">
              <div>
                <div class="or-title">正文字号</div>
                <div class="field-hint">阅读页内也可用 Ctrl + / Ctrl - 快速调整。</div>
              </div>
              <div class="range-field">
                <input
                  class="range"
                  type="range"
                  min="12"
                  max="42"
                  step="1"
                  :value="Number(store.settings.novelFontSize ?? 18)"
                  :style="{ '--pct': rangePercent(Number(store.settings.novelFontSize ?? 18), 12, 42) }"
                  @change="store.updateSettings({ novelFontSize: Number(($event.target as HTMLInputElement).value) })"
                />
                <span class="range-val">{{ store.settings.novelFontSize ?? 18 }} px</span>
              </div>
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">行距</div>
                <div class="field-hint">正文段落之间的垂直间距。</div>
              </div>
              <div class="range-field">
                <input
                  class="range"
                  type="range"
                  min="1.4"
                  max="2.6"
                  step="0.1"
                  :value="Number(store.settings.novelLineHeight ?? 1.9)"
                  :style="{ '--pct': rangePercent(Number(store.settings.novelLineHeight ?? 1.9), 1.4, 2.6) }"
                  @change="store.updateSettings({ novelLineHeight: Number(($event.target as HTMLInputElement).value) })"
                />
                <span class="range-val">{{ Number(store.settings.novelLineHeight ?? 1.9).toFixed(1) }}</span>
              </div>
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">默认阅读主题</div>
                <div class="field-hint">纸张、护眼绿与夜间模式可减少长时间阅读的视觉疲劳。</div>
              </div>
              <div class="chips">
                <button
                  v-for="item in novelThemes"
                  :key="item.key"
                  class="theme-pill"
                  :class="{ active: (store.settings.novelTheme ?? 'paper') === item.key }"
                  @click="store.updateSettings({ novelTheme: item.key })"
                >
                  <span class="tp-swatch" :style="{ background: item.color }" /> {{ item.label }}
                </button>
              </div>
            </div>
          </section>

          <section class="card card-pad stack">
            <h2 class="section-title">视频播放</h2>
            <div class="option-row">
              <div>
                <div class="or-title">默认播放倍速</div>
                <div class="field-hint">新打开的播放页会使用该倍速，播放中仍可随时调整。</div>
              </div>
              <div class="chips">
                <button
                  v-for="speed in speeds"
                  :key="speed"
                  class="chip chip-sm"
                  :class="{ active: Number(store.settings.videoSpeed ?? 1) === speed }"
                  @click="store.updateSettings({ videoSpeed: speed })"
                >
                  {{ speed }}x
                </button>
              </div>
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">自动播放下一集</div>
                <div class="field-hint">播放结束后自动切换到下一集；关闭后会停留在结束界面，由你决定是否继续。</div>
              </div>
              <ToggleSwitch :model-value="store.settings.videoAutoNext === true" @update:model-value="store.updateSettings({ videoAutoNext: $event })" />
            </div>
          </section>
        </template>

        <!-- PRIVACY -->
        <template v-else-if="activeSection === 'privacy'">
          <section class="card card-pad">
            <div class="row gap-10">
              <span class="sec-badge"><ShieldCheck /></span>
              <div>
                <h2 class="section-title">内容屏蔽规则</h2>
                <p class="field-hint mt-4">匹配到的作品会在发现、搜索、关联推荐与排行榜中隐藏，原始缓存不受影响，关闭规则即可恢复显示。</p>
              </div>
            </div>

            <div class="block-syntax mt-16">
              <div class="bs-item"><code>词</code><span>完整匹配任意标签</span></div>
              <div class="bs-item"><code>namespace:词</code><span>限定标签分类，如 <code>female:loli</code></span></div>
              <div class="bs-item"><code>title:词</code><span>匹配作品标题，英文按整词</span></div>
              <div class="bs-item"><code>tag:词</code><span>仅匹配标签，不参与标题匹配</span></div>
              <div class="bs-item"><code>regex:表达式</code><span>不区分大小写的正则，可组合命名空间</span></div>
            </div>

            <div class="row gap-8 mt-16">
              <input
                v-model="newBlockTag"
                class="input"
                placeholder="输入要屏蔽的标签或规则，例如 title:广告 或 female:regex:^step.*$"
                spellcheck="false"
                @keydown.enter="addBlockTag"
              />
              <button class="btn btn-primary" :disabled="!newBlockTag.trim()" @click="addBlockTag">添加规则</button>
            </div>

            <div v-if="blockedTags.length === 0" class="block-empty mt-16">
              <Shield /> 尚未添加任何屏蔽规则
            </div>
            <div v-else class="chips mt-16">
              <span v-for="tag in blockedTags" :key="tag" class="block-tag">
                {{ tag }}
                <button title="移除规则" @click="removeBlockTag(tag)"><Trash2 /></button>
              </span>
            </div>
          </section>

          <section class="card card-pad">
            <h2 class="section-title">显示隐私</h2>
            <div class="option-row mt-16">
              <div>
                <div class="or-title">封面模糊</div>
                <div class="field-hint">默认模糊所有作品封面，鼠标悬停时恢复清晰。适合在公共场合浏览。</div>
              </div>
              <ToggleSwitch :model-value="store.settings.blurCovers === true" @update:model-value="store.updateSettings({ blurCovers: $event })" />
            </div>
            <div class="info-banner mt-16">
              <Shield /> 收藏、进度、登录凭据与站点 Cookie 均只保存在本机；备份包含登录凭据时必须设置密码。
            </div>
          </section>
        </template>

        <!-- DOWNLOADS -->
        <template v-else-if="activeSection === 'downloads'">
          <section class="card card-pad">
            <h2 class="section-title">保存位置</h2>
            <p class="field-hint mt-8">下载的漫画、小说与视频会保存到该目录；留空则使用应用数据目录下的 downloads 文件夹。修改后仅影响之后新加入的下载任务，已存在的任务仍保留在原目录。</p>
            <div class="row gap-8 mt-12">
              <input class="input" readonly :value="store.settings.downloadDirectory || `${prefix}/downloads`" />
              <button class="btn btn-outline" @click="chooseDownloadDir"><FolderOpen /> 选择目录</button>
              <button v-if="store.settings.downloadDirectory" class="btn btn-ghost" title="恢复默认目录" @click="resetDownloadDir"><RotateCcw /></button>
            </div>
            <div class="row gap-8 mt-8">
              <button class="btn btn-ghost btn-sm" @click="openDir('downloads')"><FolderOpen /> 打开当前下载目录</button>
              <span class="field-hint">{{ store.settings.downloadDirectory ? '当前使用自定义目录' : '当前使用默认目录' }}</span>
            </div>
          </section>

          <section class="card card-pad stack">
            <h2 class="section-title">下载并发</h2>
            <div class="option-row">
              <div>
                <div class="or-title">同时下载的站点数</div>
                <div class="field-hint">同一时间最多有几个站点同时执行下载任务。</div>
              </div>
              <select class="select" style="width: 100px" :value="Number(store.settings.downloadSiteConcurrency ?? 3)" @change="store.updateSettings({ downloadSiteConcurrency: Number(($event.target as HTMLSelectElement).value) })">
                <option v-for="n in 8" :key="n" :value="n">{{ n }}</option>
              </select>
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">每站同时进行的作品数</div>
                <div class="field-hint">每个站点同时下载的作品任务数量（1–8）。</div>
              </div>
              <select class="select" style="width: 100px" :value="Number(store.settings.downloadTaskConcurrency ?? 1)" @change="store.updateSettings({ downloadTaskConcurrency: Number(($event.target as HTMLSelectElement).value) })">
                <option v-for="n in 8" :key="n" :value="n">{{ n }}</option>
              </select>
            </div>
            <div class="option-row">
              <div>
                <div class="or-title">每个漫画任务同时下载的图片数</div>
                <div class="field-hint">数值越大下载越快，但也会占用更多带宽与站点请求额度。</div>
              </div>
              <select class="select" style="width: 100px" :value="Number(store.settings.downloadConcurrency ?? 3)" @change="store.updateSettings({ downloadConcurrency: Number(($event.target as HTMLSelectElement).value) })">
                <option v-for="n in 8" :key="n" :value="n">{{ n }}</option>
              </select>
            </div>
            <p class="field-hint">调低并发不会中断正在运行的任务，新设置会在后续排队时生效。</p>
          </section>

          <section class="card card-pad">
            <h2 class="section-title">清理</h2>
            <div class="option-row mt-16">
              <div>
                <div class="or-title">删除已读作品的下载</div>
                <div class="field-hint">把已经读完的漫画、小说与视频从本地移除，释放磁盘空间。收藏与进度会保留。</div>
              </div>
              <button class="btn btn-outline" @click="deleteReadDownloads"><Trash2 /> 清理已读下载</button>
            </div>
          </section>
        </template>

        <!-- NETWORK -->
        <template v-else-if="activeSection === 'network'">
          <section class="card card-pad">
            <h2 class="section-title">域名解析</h2>
            <div class="option-row mt-16">
              <div>
                <div class="or-title">备用 DNS</div>
                <div class="field-hint">原生请求解析失败时，通过 HTTPS 向 Google Public DNS 查询站点或媒体域名的 IPv4 记录。部分地区可能需要代理才能生效。</div>
              </div>
              <ToggleSwitch :model-value="store.settings.siteDnsFallback === true" @update:model-value="store.updateSettings({ siteDnsFallback: $event })" />
            </div>
            <div class="info-banner mt-16">
              <Wifi /> 本应用使用系统网络直接连接站点，TLS 校验始终保持开启。站点内容来自第三方，可能需要登录、完成站点验证或使用系统代理才能访问。
            </div>
          </section>

          <section class="card card-pad">
            <h2 class="section-title">搜索站点</h2>
            <div class="option-row mt-16">
              <div>
                <div class="or-title">跨站聚合搜索范围</div>
                <div class="field-hint">当前选择：{{ Array.isArray(store.settings.aggregateSites) && store.settings.aggregateSites.length > 0 ? `${store.settings.aggregateSites.length} 个站点（自定义）` : '推荐站点集合' }}。可在搜索页右上角「搜索站点」中调整。</div>
              </div>
              <button class="btn btn-outline" @click="router.push('/search')"><Sparkles /> 打开搜索页</button>
            </div>
          </section>
        </template>

        <!-- DICTIONARIES -->
        <template v-else-if="activeSection === 'dictionary'">
          <section class="card card-pad">
            <div class="row-between wrap gap-12">
              <div>
                <h2 class="section-title">已安装词包</h2>
                <p class="field-hint mt-4">标签翻译词包用于站点内标签与搜索联想的中文显示，命中词包时不再请求机器翻译。</p>
              </div>
              <button class="btn btn-ghost btn-sm" :disabled="dictLoading" @click="loadDictionaries"><RefreshCw :class="{ spin: dictLoading }" /> 刷新</button>
            </div>
            <div v-if="installedDicts.length === 0" class="block-empty mt-16"><Languages /> 尚未安装任何翻译词包</div>
            <div v-else class="dict-list mt-16">
              <div v-for="pack in installedDicts" :key="`${pack.source}:${pack.locale}`" class="dict-row">
                <span class="dict-lang">{{ localeLabel(pack.locale) }}</span>
                <div class="grow" style="min-width: 0">
                  <b class="ellipsis">{{ sourceLabel(pack.source) }}</b>
                  <div class="faint" style="font-size: 11.5px">{{ pack.source }} · {{ pack.locale }}</div>
                </div>
                <button class="btn btn-ghost btn-sm" :disabled="dictBusy === `${pack.source}:${pack.locale}`" @click="removeDict(pack)"><Trash2 /> 移除</button>
              </div>
            </div>
          </section>

          <section class="card card-pad">
            <div class="row-between wrap gap-12">
              <div>
                <h2 class="section-title">官方词包</h2>
                <p class="field-hint mt-4">从官方仓库获取可用的标签翻译词包列表，按需下载并校验后安装到本机。</p>
              </div>
              <button class="btn btn-primary btn-sm" :disabled="officialLoading" @click="loadOfficial">
                <Loader2 v-if="officialLoading" class="spin" /> <RefreshCw v-else /> {{ officialDicts.length ? '重新获取' : '获取在线词包列表' }}
              </button>
            </div>
            <div v-if="officialError" class="error-banner mt-16"><AlertTriangle /> <span class="grow">{{ officialError }}</span></div>
            <template v-if="officialDicts.length > 0">
              <div class="search-box mt-16">
                <component :is="SearchIcon" />
                <input v-model="dictFilter" class="input" placeholder="筛选站点或语言…" style="height: 38px" />
              </div>
              <div class="dict-list mt-12">
                <div v-for="pack in filteredOfficial" :key="`${pack.source}:${pack.locale}`" class="dict-row">
                  <span class="dict-lang">{{ localeLabel(pack.locale) }}</span>
                  <div class="grow" style="min-width: 0">
                    <b class="ellipsis">{{ sourceLabel(pack.source) }}</b>
                    <div class="faint" style="font-size: 11.5px">{{ pack.source }} · {{ pack.locale }}<template v-if="pack.version"> · v{{ pack.version }}</template></div>
                  </div>
                  <span v-if="pack.installed" class="badge badge-ok"><Check style="width: 11px; height: 11px" /> 已安装</span>
                  <button v-else class="btn btn-soft btn-sm" :disabled="dictBusy === `${pack.source}:${pack.locale}`" @click="installOfficial(pack)">
                    <Loader2 v-if="dictBusy === `${pack.source}:${pack.locale}`" class="spin" /> 安装
                  </button>
                </div>
                <div v-if="filteredOfficial.length === 0" class="block-empty">没有匹配的词包</div>
              </div>
            </template>
          </section>
        </template>

        <!-- BACKUP -->
        <template v-else-if="activeSection === 'backup'">
          <section class="card card-pad">
            <h2 class="section-title">创建备份</h2>
            <p class="field-hint mt-8">备份会包含收藏、阅读进度、订阅、设置与站点数据，不包含已下载的媒体文件。手动备份默认使用密码加密。</p>
            <div class="stack mt-16">
              <div class="field">
                <label>备份密码（推荐，留空则创建未加密备份）</label>
                <input v-model="backupPassword" class="input" type="password" placeholder="设置一个用于加密备份的密码" autocomplete="new-password" />
              </div>
              <div class="option-row">
                <div>
                  <div class="or-title">包含登录凭据与 Cookie</div>
                  <div class="field-hint">勾选后可在其他设备复用站点登录状态，但必须设置备份密码；过期或绑定设备的会话可能仍需重新验证。</div>
                </div>
                <ToggleSwitch v-model="backupWithCredentials" />
              </div>
              <button class="btn btn-primary" style="align-self: flex-start" :disabled="backupBusy" @click="createBackup">
                <Loader2 v-if="backupBusy" class="spin" /> <DatabaseBackup v-else /> 创建备份
              </button>
              <div v-if="lastBackup" class="info-banner">
                <Check /> <span class="grow selectable">备份已保存到：<b>{{ lastBackup }}</b></span>
                <button class="btn btn-ghost btn-sm" @click="openDir('backups')"><FolderOpen /> 打开目录</button>
              </div>
            </div>
          </section>

          <section class="card card-pad">
            <h2 class="section-title">恢复备份</h2>
            <p class="field-hint mt-8">恢复时会合并备份中的数据，不会删除当前书库中已有的收藏与进度。含登录凭据的备份必须输入创建时设置的密码。</p>
            <div class="row gap-8 mt-16 wrap">
              <button class="btn btn-outline" @click="pickRestoreFile"><FolderOpen /> 选择备份文件并恢复</button>
              <button class="btn btn-ghost" @click="openDir('backups')"><FolderOpen /> 打开备份目录</button>
            </div>
          </section>
        </template>

        <!-- STORAGE -->
        <template v-else-if="activeSection === 'storage'">
          <section class="card card-pad">
            <div class="row-between wrap gap-12">
              <div>
                <h2 class="section-title">存储占用</h2>
                <p class="field-hint mt-4">总计约 <b>{{ formatBytes(storageTotal) }}</b></p>
              </div>
              <div class="row gap-8">
                <button class="btn btn-ghost btn-sm" :disabled="usageLoading" @click="loadUsage"><RefreshCw :class="{ spin: usageLoading }" /> 重新统计</button>
                <button class="btn btn-outline btn-sm" @click="clearCache"><Trash2 /> 清理缓存</button>
              </div>
            </div>
            <div v-if="usage" class="storage-bars mt-20">
              <div class="storage-total">
                <div
                  v-for="row in storageRows"
                  :key="row.label"
                  class="st-seg"
                  :style="{ width: `${storageTotal > 0 ? Math.max(row.bytes > 0 ? 1.5 : 0, (row.bytes / storageTotal) * 100) : 0}%`, background: row.color }"
                />
              </div>
              <div class="storage-legend mt-16">
                <div v-for="row in storageRows" :key="row.label" class="sl-row">
                  <span class="sl-dot" :style="{ background: row.color }" />
                  <span class="grow">{{ row.label }}</span>
                  <b>{{ formatBytes(row.bytes) }}</b>
                </div>
              </div>
            </div>
            <div v-else class="block-empty mt-16">正在统计存储占用…</div>
            <div class="row gap-8 mt-16 wrap">
              <button class="btn btn-ghost btn-sm" @click="openDir('support')"><FolderOpen /> 数据目录</button>
              <button class="btn btn-ghost btn-sm" @click="openDir('cache')"><FolderOpen /> 缓存目录</button>
              <button class="btn btn-ghost btn-sm" @click="openDir('downloads')"><FolderOpen /> 下载目录</button>
            </div>
          </section>
        </template>

        <!-- ABOUT -->
        <template v-else>
          <section class="about-hero card">
            <div class="ah-glow" />
            <img src="/icon.png" alt="NewKK" />
            <div>
              <h2>New<span>KK</span> <em>Vue Desktop</em></h2>
              <p>基于 Vue 3 + Tauri 2 构建的桌面客户端，内置共享 Rust 运行时、站点插件引擎与本地书库。</p>
            </div>
          </section>

          <section class="card card-pad stack">
            <h2 class="section-title">版本信息</h2>
            <div class="kv-row"><span>桌面界面版本</span><b>{{ store.boot?.version ?? '1.0.0' }}</b></div>
            <div class="kv-row"><span>核心运行时（park-ffi）</span><b>{{ store.boot?.coreVersion ?? '0.17.6' }}</b></div>
            <div class="kv-row"><span>内置站点插件</span><b>{{ store.sources.length }} 个</b></div>
            <div class="kv-row"><span>数据目录</span><span class="selectable faint ellipsis" style="max-width: 60%">{{ store.boot?.supportDir }}</span></div>
            <div class="kv-row"><span>缓存目录</span><span class="selectable faint ellipsis" style="max-width: 60%">{{ store.boot?.cacheDir }}</span></div>
          </section>

          <section class="card card-pad stack">
            <h2 class="section-title">使用说明</h2>
            <ul class="about-list">
              <li>内容全部来自第三方站点，应用不托管任何原站内容；站点可用性由原站与网络环境决定。</li>
              <li>评论、回复与站内互动仅供阅读（原站账号登录后可访问需要登录的内容）。</li>
              <li>快捷键：<span class="kbd">Ctrl</span> + <span class="kbd">K</span> 打开命令面板；阅读页 <span class="kbd">←</span> <span class="kbd">→</span> 翻页、<span class="kbd">F</span> 全屏、<span class="kbd">C</span> 裁剪白边、<span class="kbd">M</span> 切换模式；播放页 <span class="kbd">空格</span> 播放/暂停、<span class="kbd">←</span> <span class="kbd">→</span> 快退/快进、<span class="kbd">F</span> 全屏。</li>
              <li>备份文件请妥善保管；包含登录凭据的备份必须使用密码加密。</li>
            </ul>
            <div class="row gap-8 wrap">
              <button class="btn btn-ghost btn-sm" @click="store.updateSettings({ adultConfirmed: false })"><AlertTriangle /> 重新显示年龄确认</button>
            </div>
          </section>
        </template>
      </div>
    </div>

    <!-- restore modal -->
    <Modal v-model="restoreOpen" title="恢复备份" :subtitle="restoreFile" width="460px">
      <div class="stack">
        <div class="info-banner">恢复会合并备份中的收藏、进度、设置与站点数据，不会删除当前已有数据。恢复完成后应用会重新加载。</div>
        <div v-if="restoreError" class="error-banner"><AlertTriangle /> <span>{{ restoreError }}</span></div>
        <div class="field">
          <label>备份密码（未加密备份请留空）</label>
          <input v-model="restorePassword" class="input" type="password" placeholder="创建备份时设置的密码" @keydown.enter="confirmRestore" />
        </div>
      </div>
      <template #footer>
        <button class="btn btn-ghost" @click="restoreOpen = false">取消</button>
        <button class="btn btn-primary" :disabled="restoreBusy" @click="confirmRestore">
          <Loader2 v-if="restoreBusy" class="spin" /> 确认恢复
        </button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.settings-page {
  padding-top: 14px;
}
.settings-layout {
  display: grid;
  grid-template-columns: 250px minmax(0, 1fr);
  gap: 18px;
  align-items: start;
}
.settings-nav {
  padding: 10px;
  border-radius: 20px;
  position: sticky;
  top: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.sn-item {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 10px 11px;
  border-radius: 13px;
  text-align: left;
  transition: all 0.18s var(--ease);
}
.sn-item:hover {
  background: var(--hover);
}
.sn-item.active {
  background: linear-gradient(110deg, var(--accent-soft), rgba(var(--accent-rgb), 0.03));
}
.sn-icon {
  width: 34px;
  height: 34px;
  border-radius: 10px;
  background: var(--hover);
  color: var(--text-2);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  transition: all 0.2s;
}
.sn-icon svg {
  width: 16px;
  height: 16px;
}
.sn-item.active .sn-icon {
  background: var(--accent-grad);
  color: #fff;
  box-shadow: 0 6px 14px -7px var(--accent-glow);
}
.sn-text {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}
.sn-text b {
  font-size: 13.5px;
  font-weight: 650;
  color: var(--text-2);
}
.sn-item.active .sn-text b {
  color: var(--text);
}
.sn-text em {
  font-style: normal;
  font-size: 11px;
  color: var(--text-3);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.settings-content {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}
.settings-content > .card {
  border-radius: 22px;
}

.option-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 22px;
  padding: 14px 0;
  border-top: 1px solid var(--border);
}
.option-row:first-of-type {
  border-top: none;
  padding-top: 0;
}
.option-row:last-child {
  padding-bottom: 0;
}
.or-title {
  font-size: 13.5px;
  font-weight: 650;
  color: var(--text);
}
.option-row .field-hint {
  margin-top: 3px;
  max-width: 560px;
}

/* theme cards */
.theme-cards {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
}
.theme-card {
  position: relative;
  padding: 10px;
  border-radius: 16px;
  border: 1.5px solid var(--border);
  background: var(--hover);
  transition: all 0.2s var(--ease);
  text-align: center;
}
.theme-card:hover {
  border-color: var(--border-strong);
  transform: translateY(-2px);
}
.theme-card.active {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-ring);
}
.tc-preview {
  height: 84px;
  border-radius: 10px;
  overflow: hidden;
  display: flex;
  border: 1px solid var(--border);
  margin-bottom: 9px;
}
.prev-dark {
  background: #0c0e17;
}
.prev-dark .tc-side {
  background: #131624;
}
.prev-dark .tc-bar,
.prev-dark .tc-cards div {
  background: #1d2135;
}
.prev-light {
  background: #f3f4fa;
}
.prev-light .tc-side {
  background: #ffffff;
}
.prev-light .tc-bar,
.prev-light .tc-cards div {
  background: #e2e5f0;
}
.prev-system {
  background: linear-gradient(to right, #f3f4fa 0 50%, #0c0e17 50% 100%);
}
.prev-system .tc-side {
  background: linear-gradient(to right, #ffffff 0 50%, #131624 50% 100%);
}
.prev-system .tc-bar,
.prev-system .tc-cards div {
  background: linear-gradient(to right, #dfe2ee 0 50%, #1d2135 50% 100%);
}
.tc-side {
  width: 22%;
  height: 100%;
}
.tc-body {
  flex: 1;
  padding: 8px;
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.tc-bar {
  height: 8px;
  width: 60%;
  border-radius: 4px;
}
.tc-cards {
  flex: 1;
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 5px;
}
.tc-cards div {
  border-radius: 4px;
}
.tc-label {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  font-size: 12.5px;
  font-weight: 650;
  color: var(--text-2);
}
.tc-label svg {
  width: 14px;
  height: 14px;
}
.theme-card.active .tc-label {
  color: var(--accent);
}
.tc-check {
  position: absolute;
  top: 15px;
  right: 15px;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: var(--accent-grad);
  color: #fff;
  display: flex;
  align-items: center;
  justify-content: center;
}
.tc-check svg {
  width: 12px;
  height: 12px;
}

/* accents */
.accent-row {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
}
.accent-item {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  padding: 8px 12px;
  border-radius: 14px;
  border: 1.5px solid transparent;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-2);
  transition: all 0.2s;
}
.accent-item:hover {
  background: var(--hover);
}
.accent-item.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--text);
}
.accent-dot {
  width: 30px;
  height: 30px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.3), 0 6px 14px -6px rgba(0, 0, 0, 0.4);
}
.accent-dot svg {
  width: 15px;
  height: 15px;
}

/* reading modes */
.mode-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}
.mode-card {
  padding: 13px 15px;
  border-radius: 15px;
  border: 1.5px solid var(--border);
  background: var(--hover);
  text-align: left;
  display: flex;
  flex-direction: column;
  gap: 4px;
  transition: all 0.2s var(--ease);
}
.mode-card:hover {
  border-color: var(--border-strong);
}
.mode-card.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  box-shadow: 0 0 0 3px var(--accent-ring);
}
.mode-card b {
  font-size: 13.5px;
  font-weight: 700;
}
.mode-card span {
  font-size: 12px;
  color: var(--text-3);
  line-height: 1.5;
}
.mode-card.active span {
  color: var(--text-2);
}
.range-field {
  display: flex;
  align-items: center;
  gap: 12px;
  width: 240px;
  flex-shrink: 0;
}
.range-val {
  font-size: 12.5px;
  font-weight: 700;
  color: var(--text-2);
  min-width: 48px;
  text-align: right;
}
.theme-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 32px;
  padding: 0 12px;
  border-radius: 10px;
  border: 1.5px solid var(--border);
  background: var(--hover);
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-2);
  transition: all 0.2s;
}
.theme-pill:hover {
  border-color: var(--border-strong);
}
.theme-pill.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--text);
}
.tp-swatch {
  width: 14px;
  height: 14px;
  border-radius: 5px;
  border: 1px solid var(--border-strong);
}

/* privacy */
.sec-badge {
  width: 40px;
  height: 40px;
  border-radius: 13px;
  background: var(--accent-soft);
  color: var(--accent);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.sec-badge svg {
  width: 19px;
  height: 19px;
}
.block-syntax {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
  gap: 8px;
  padding: 13px;
  border-radius: 14px;
  background: var(--hover);
}
.bs-item {
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: 12px;
  color: var(--text-3);
}
.bs-item code {
  font-family: ui-monospace, monospace;
  font-size: 11.5px;
  color: var(--accent);
  font-weight: 600;
}
.block-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 26px;
  border-radius: 14px;
  border: 1px dashed var(--border-strong);
  color: var(--text-3);
  font-size: 13px;
}
.block-empty svg {
  width: 17px;
  height: 17px;
}
.block-tag {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 32px;
  padding: 0 6px 0 12px;
  border-radius: 10px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12.5px;
  font-weight: 600;
}
.block-tag button {
  width: 22px;
  height: 22px;
  border-radius: 7px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
  opacity: 0.7;
}
.block-tag button:hover {
  background: rgba(var(--accent-rgb), 0.2);
  opacity: 1;
}
.block-tag svg {
  width: 12px;
  height: 12px;
}

/* dictionaries */
.dict-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 420px;
  overflow-y: auto;
}
.dict-row {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 9px 12px;
  border-radius: 12px;
  background: var(--hover);
  font-size: 13px;
}
.dict-row b {
  font-weight: 650;
  display: block;
}
.dict-lang {
  height: 24px;
  padding: 0 9px;
  border-radius: 7px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 11.5px;
  font-weight: 700;
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
}

/* storage bars */
.storage-total {
  height: 14px;
  border-radius: 99px;
  overflow: hidden;
  display: flex;
  background: var(--surface-3);
  gap: 2px;
}
.st-seg {
  height: 100%;
  transition: width 0.5s var(--ease);
}
.storage-legend {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.sl-row {
  display: flex;
  align-items: center;
  gap: 9px;
  font-size: 13px;
  color: var(--text-2);
}
.sl-dot {
  width: 9px;
  height: 9px;
  border-radius: 3px;
  flex-shrink: 0;
}
.sl-row b {
  color: var(--text);
  font-weight: 700;
}

/* about */
.about-hero {
  position: relative;
  overflow: hidden;
  display: flex;
  align-items: center;
  gap: 20px;
  padding: 26px;
  border-radius: 22px;
  background: linear-gradient(130deg, rgba(139, 123, 255, 0.22), rgba(var(--accent-rgb), 0.12) 55%, var(--surface));
}
.ah-glow {
  position: absolute;
  width: 260px;
  height: 260px;
  right: -60px;
  top: -100px;
  border-radius: 50%;
  background: var(--accent);
  opacity: 0.25;
  filter: blur(70px);
}
.about-hero img {
  width: 68px;
  height: 68px;
  border-radius: 20px;
  box-shadow: 0 16px 34px -14px var(--accent-glow), 0 0 0 1px var(--border);
  position: relative;
  flex-shrink: 0;
}
.about-hero h2 {
  font-size: 24px;
  font-weight: 800;
  letter-spacing: -0.03em;
  position: relative;
}
.about-hero h2 span {
  background: var(--accent-grad);
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
}
.about-hero h2 em {
  font-style: normal;
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.08em;
  padding: 3px 9px;
  border-radius: 99px;
  background: var(--accent-soft);
  color: var(--accent);
  vertical-align: middle;
  margin-left: 6px;
}
.about-hero p {
  position: relative;
  margin-top: 7px;
  font-size: 13px;
  line-height: 1.65;
  color: var(--text-2);
}
.kv-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 9px 0;
  border-top: 1px solid var(--border);
  font-size: 13px;
  color: var(--text-2);
}
.kv-row:first-of-type {
  border-top: none;
}
.kv-row b {
  color: var(--text);
  font-weight: 650;
}
.about-list {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 9px;
  font-size: 13px;
  line-height: 1.75;
  color: var(--text-2);
}
.about-list .kbd {
  height: 20px;
  padding: 0 6px;
  margin: 0 1px;
}
.spin {
  animation: spin 0.8s linear infinite;
}
@media (max-width: 980px) {
  .settings-layout {
    grid-template-columns: 1fr;
  }
  .settings-nav {
    position: static;
    flex-direction: row;
    overflow-x: auto;
  }
  .sn-text em {
    display: none;
  }
}
</style>
