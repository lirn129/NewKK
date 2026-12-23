<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  AlertTriangle,
  ArrowLeft,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Minus,
  Plus,
  SkipBack,
  SkipForward,
  Type,
  WifiOff,
} from 'lucide-vue-next'
import { api, type Chapter } from '../api'
import { useAppStore } from '../store'
import { clamp } from '../utils'

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const source = computed(() => String(route.params.source ?? ''))
const work = computed(() => String(route.params.work ?? ''))
const chapter = computed(() => String(route.params.chapter ?? '_'))
const chapterTitle = computed(() => String(route.query.ct || chapter.value || ''))
const workTitle = computed(() => String(route.query.wt || store.previewOf(source.value, work.value)?.title || ''))

const loading = ref(true)
const error = ref('')
const doc = ref<{ title: string; text: string; paragraphs: string[]; offline: boolean } | null>(null)
const currentParagraph = ref(0)
const showPanel = ref(false)
const scrollEl = ref<HTMLElement | null>(null)
const paraEls: (HTMLElement | null)[] = []
let saveTimer: number | undefined
let restoring = false

const fontSize = computed(() => clamp(Number(store.settings.novelFontSize ?? 18), 12, 42))
const lineHeight = computed(() => clamp(Number(store.settings.novelLineHeight ?? 1.9), 1.4, 2.6))
const theme = computed(() => String(store.settings.novelTheme ?? 'paper'))
const resolvedTheme = computed(() => (theme.value === 'system' ? store.resolvedTheme : theme.value))
const total = computed(() => doc.value?.paragraphs.length ?? 0)

const chapters = computed<Chapter[]>(() => {
  const detail = store.previewOf(source.value, work.value)
  const list = (detail as any)?.chapters
  return Array.isArray(list) ? (list as Chapter[]) : []
})
const chapterIndex = computed(() => chapters.value.findIndex((c) => c.id === chapter.value))
const prevChapter = computed(() => (chapterIndex.value > 0 ? chapters.value[chapterIndex.value - 1] : null))
const nextChapter = computed(() =>
  chapterIndex.value >= 0 && chapterIndex.value < chapters.value.length - 1 ? chapters.value[chapterIndex.value + 1] : null,
)

const themes = [
  { key: 'paper', label: '纸张', swatch: '#f3ead8' },
  { key: 'white', label: '白色', swatch: '#ffffff' },
  { key: 'green', label: '护眼', swatch: '#cde5d0' },
  { key: 'dark', label: '夜间', swatch: '#14161f' },
  { key: 'system', label: '跟随系统', swatch: 'linear-gradient(135deg,#fff 50%,#14161f 50%)' },
]

function setParaRef(el: any, index: number) {
  paraEls[index] = el as HTMLElement | null
}

async function open() {
  loading.value = true
  error.value = ''
  doc.value = null
  paraEls.length = 0
  currentParagraph.value = 0
  try {
    const progress = await api.chapterProgress(source.value, work.value, chapter.value).catch(() => null)
    const result = await api.novelChapter(source.value, work.value, chapter.value, true, String(store.settings.language ?? 'zh-Hans'))
    doc.value = result
    loading.value = false
    await nextTick()
    const start = progress ? clamp(progress.pageIndex, 0, Math.max(0, result.paragraphs.length - 1)) : 0
    currentParagraph.value = start
    if (start > 0) {
      restoring = true
      await nextTick()
      const container = scrollEl.value
      const target = paraEls[start]
      if (container && target) {
        container.scrollTop += target.getBoundingClientRect().top - container.getBoundingClientRect().top - 28
      }
      window.setTimeout(() => (restoring = false), 300)
    }
  } catch (e: any) {
    loading.value = false
    error.value = e?.message ?? '章节加载失败'
  }
}

function onScroll() {
  if (!scrollEl.value || !doc.value) return
  const rootTop = scrollEl.value.getBoundingClientRect().top
  let best = currentParagraph.value
  for (let i = 0; i < paraEls.length; i++) {
    const el = paraEls[i]
    if (!el) continue
    if (el.getBoundingClientRect().top - rootTop <= 140) best = i
    else break
  }
  if (best !== currentParagraph.value) {
    currentParagraph.value = best
  }
  scheduleSave()
}

function scheduleSave() {
  if (restoring || !doc.value || total.value <= 0) return
  window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => {
    void api
      .saveComicProgress(source.value, work.value, chapter.value, chapterTitle.value, currentParagraph.value, total.value, chapter.value)
      .catch(() => undefined)
  }, 800)
}

async function flushProgress() {
  window.clearTimeout(saveTimer)
  if (doc.value && total.value > 0) {
    try {
      await api.saveComicProgress(source.value, work.value, chapter.value, chapterTitle.value, currentParagraph.value, total.value, chapter.value)
    } catch {
      /* ignore */
    }
  }
}

function changeFont(delta: number) {
  const next = clamp(fontSize.value + delta, 12, 42)
  void store.updateSettings({ novelFontSize: next }).catch(() => undefined)
}

function setTheme(key: string) {
  void store.updateSettings({ novelTheme: key }).catch(() => undefined)
}

function goChapter(target: Chapter | null) {
  if (!target) return
  router.replace({ name: 'novel-reader', params: { source: source.value, work: work.value, chapter: target.id }, query: { ct: target.title || '', wt: workTitle.value } })
}

function exitReader() {
  if (window.history.length > 1) router.back()
  else router.push({ name: 'work', params: { source: source.value, id: work.value } })
}

function onKey(event: KeyboardEvent) {
  if (event.key === 'ArrowLeft' && prevChapter.value) goChapter(prevChapter.value)
  else if (event.key === 'ArrowRight' && nextChapter.value) goChapter(nextChapter.value)
  else if ((event.ctrlKey || event.metaKey) && (event.key === '=' || event.key === '+')) {
    event.preventDefault()
    changeFont(1)
  } else if ((event.ctrlKey || event.metaKey) && event.key === '-') {
    event.preventDefault()
    changeFont(-1)
  }
}

watch(
  () => chapter.value,
  async (next, prev) => {
    if (prev && next !== prev) {
      await flushProgress()
      void open()
    }
  },
)

onMounted(() => {
  window.addEventListener('keydown', onKey)
  void open()
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey)
  void flushProgress()
})
</script>

<template>
  <div class="novel-reader" :class="`theme-${resolvedTheme}`">
    <header class="n-top">
      <div class="n-top-left">
        <button class="n-btn" title="返回" @click="exitReader"><ArrowLeft /></button>
        <div class="n-titles">
          <div class="n-work ellipsis">{{ workTitle || '阅读' }}</div>
          <div class="n-chapter ellipsis">
            {{ chapterTitle }}
            <span v-if="doc?.offline" class="n-offline"><WifiOff /> 离线</span>
          </div>
        </div>
      </div>

      <div class="n-top-right">
        <span v-if="total > 0" class="n-progress">{{ currentParagraph + 1 }} / {{ total }}</span>
        <div class="n-font">
          <button class="n-btn" title="减小字号 (Ctrl -)" @click="changeFont(-1)"><Minus /></button>
          <span class="n-font-val"><Type /> {{ fontSize }}</span>
          <button class="n-btn" title="增大字号 (Ctrl +)" @click="changeFont(1)"><Plus /></button>
        </div>
        <div class="n-theme-wrap">
          <button class="n-btn" :class="{ on: showPanel }" title="阅读主题" @click="showPanel = !showPanel"><ChevronDown /></button>
          <div v-if="showPanel" class="n-theme-pop">
            <button
              v-for="item in themes"
              :key="item.key"
              class="n-theme-item"
              :class="{ active: theme === item.key }"
              @click="setTheme(item.key); showPanel = false"
            >
              <span class="n-swatch" :style="{ background: item.swatch }" />
              {{ item.label }}
            </button>
            <div class="n-line-height">
              <span>行距</span>
              <input
                class="range"
                type="range"
                min="1.4"
                max="2.6"
                step="0.1"
                :value="lineHeight"
                :style="{ '--pct': `${((lineHeight - 1.4) / 1.2) * 100}%` }"
                @input="store.updateSettings({ novelLineHeight: Number(($event.target as HTMLInputElement).value) })"
              />
            </div>
          </div>
        </div>
      </div>
    </header>

    <div v-if="loading" class="n-center">
      <span class="spinner spinner-lg" />
      <span>正在加载正文…</span>
    </div>

    <div v-else-if="error && !doc" class="n-center n-error">
      <AlertTriangle style="width: 34px; height: 34px" />
      <div class="n-error-title">正文加载失败</div>
      <div class="n-error-desc">{{ error }}</div>
      <div class="row gap-10">
        <button class="n-pill" @click="open">重试</button>
        <button class="n-pill ghost" @click="exitReader">返回</button>
      </div>
    </div>

    <main v-else-if="doc" ref="scrollEl" class="n-scroll" @scroll.passive="onScroll" @click="showPanel = false">
      <article class="n-article" :style="{ fontSize: `${fontSize}px`, lineHeight }">
        <h1 v-if="doc.title" class="n-heading">{{ doc.title }}</h1>
        <div class="n-divider" />
        <p
          v-for="(paragraph, index) in doc.paragraphs"
          :key="index"
          :ref="(el) => setParaRef(el, index)"
          class="n-para selectable"
          :class="{ near: Math.abs(index - currentParagraph) <= 1 }"
        >
          {{ paragraph }}
        </p>

        <div class="n-end">
          <div class="n-end-line" />
          <div class="n-end-actions">
            <button v-if="prevChapter" class="n-pill ghost" @click="goChapter(prevChapter)"><SkipBack /> 上一章</button>
            <button class="n-pill ghost" @click="exitReader"><ArrowLeft /> 返回详情</button>
            <button v-if="nextChapter" class="n-pill" @click="goChapter(nextChapter)">下一章 <SkipForward /></button>
          </div>
        </div>
      </article>
    </main>

    <footer v-if="doc && total > 0" class="n-bottom">
      <button class="n-bottom-btn" :disabled="!prevChapter" @click="goChapter(prevChapter)"><ChevronLeft /> 上一章</button>
      <div class="n-bottom-mid">
        <div class="progress"><span :style="{ width: `${((currentParagraph + 1) / total) * 100}%` }" /></div>
      </div>
      <button class="n-bottom-btn" :disabled="!nextChapter" @click="goChapter(nextChapter)">下一章 <ChevronRight /></button>
    </footer>
  </div>
</template>

<style scoped>
.novel-reader {
  --n-bg: #f3ead8;
  --n-text: #2b2418;
  --n-muted: #8a7d68;
  --n-line: rgba(43, 36, 24, 0.12);
  --n-bar: rgba(243, 234, 216, 0.86);
  height: 100%;
  width: 100%;
  display: flex;
  flex-direction: column;
  background: var(--n-bg);
  color: var(--n-text);
  position: relative;
  transition: background 0.3s, color 0.3s;
  overflow: hidden;
}
.novel-reader.theme-white {
  --n-bg: #ffffff;
  --n-text: #1c1e26;
  --n-muted: #888c9c;
  --n-line: rgba(20, 23, 40, 0.1);
  --n-bar: rgba(255, 255, 255, 0.88);
}
.novel-reader.theme-green {
  --n-bg: #cfe5d2;
  --n-text: #1d3324;
  --n-muted: #5e7d66;
  --n-line: rgba(29, 51, 36, 0.14);
  --n-bar: rgba(207, 229, 210, 0.88);
}
.novel-reader.theme-dark {
  --n-bg: #10121b;
  --n-text: #d6d9e6;
  --n-muted: #7a8098;
  --n-line: rgba(255, 255, 255, 0.09);
  --n-bar: rgba(16, 18, 27, 0.88);
  --accent: #ff8a7a;
  --accent-grad: linear-gradient(135deg, #ff6b5e, #ff9f6b);
  --accent-soft: rgba(255, 107, 94, 0.16);
}
.n-top {
  height: 62px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 0 18px;
  background: var(--n-bar);
  border-bottom: 1px solid var(--n-line);
  backdrop-filter: blur(18px);
  z-index: 10;
}
.n-top-left {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  flex: 1;
}
.n-titles {
  min-width: 0;
}
.n-work {
  font-size: 13px;
  font-weight: 700;
  line-height: 1.3;
}
.n-chapter {
  font-size: 11.5px;
  color: var(--n-muted);
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 1px;
}
.n-offline {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  color: #16a34a;
  font-weight: 600;
}
.n-offline svg {
  width: 11px;
  height: 11px;
}
.n-top-right {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-shrink: 0;
}
.n-progress {
  font-size: 12.5px;
  font-weight: 700;
  color: var(--n-muted);
  font-variant-numeric: tabular-nums;
}
.n-btn {
  width: 36px;
  height: 36px;
  border-radius: 11px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--n-text);
  opacity: 0.75;
  transition: all 0.2s;
}
.n-btn:hover {
  background: var(--n-line);
  opacity: 1;
}
.n-btn.on {
  background: var(--accent-soft);
  color: var(--accent);
  opacity: 1;
}
.n-btn svg {
  width: 17px;
  height: 17px;
}
.n-font {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 3px;
  border-radius: 12px;
  border: 1px solid var(--n-line);
}
.n-font-val {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0 6px;
  font-size: 12.5px;
  font-weight: 700;
  min-width: 54px;
  justify-content: center;
}
.n-font-val svg {
  width: 14px;
  height: 14px;
}
.n-theme-wrap {
  position: relative;
}
.n-theme-pop {
  position: absolute;
  right: 0;
  top: 46px;
  width: 210px;
  padding: 8px;
  border-radius: 16px;
  background: var(--n-bg);
  border: 1px solid var(--n-line);
  box-shadow: 0 20px 44px -18px rgba(0, 0, 0, 0.35);
  display: flex;
  flex-direction: column;
  gap: 2px;
  z-index: 20;
}
.n-theme-item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  border-radius: 10px;
  font-size: 13px;
  font-weight: 600;
  color: var(--n-text);
  text-align: left;
}
.n-theme-item:hover {
  background: var(--n-line);
}
.n-theme-item.active {
  background: var(--accent-soft);
  color: var(--accent);
}
.n-swatch {
  width: 20px;
  height: 20px;
  border-radius: 7px;
  border: 1px solid var(--n-line);
  flex-shrink: 0;
}
.n-line-height {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 8px 4px;
  margin-top: 4px;
  border-top: 1px solid var(--n-line);
  font-size: 12px;
  color: var(--n-muted);
}
.n-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 44px 24px 80px;
  scroll-behavior: smooth;
}
.n-article {
  max-width: 740px;
  margin: 0 auto;
  font-family: 'Noto Serif SC', 'Source Han Serif SC', 'Songti SC', 'SimSun', Georgia, serif;
}
.n-heading {
  font-size: 1.55em;
  font-weight: 700;
  letter-spacing: 0.01em;
  text-align: center;
  margin-bottom: 22px;
}
.n-divider {
  width: 46px;
  height: 3px;
  border-radius: 99px;
  background: var(--accent);
  margin: 0 auto 34px;
  opacity: 0.8;
}
.n-para {
  text-indent: 2em;
  margin: 0 0 0.9em;
  text-align: justify;
  word-break: break-word;
  transition: opacity 0.3s;
}
.n-end {
  margin-top: 54px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 22px;
}
.n-end-line {
  width: 120px;
  height: 1px;
  background: var(--n-line);
}
.n-end-actions {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  justify-content: center;
  font-family: var(--font);
}
.n-center {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  color: var(--n-muted);
  font-size: 13.5px;
}
.n-error-title {
  font-size: 18px;
  font-weight: 700;
  color: var(--n-text);
}
.n-error-desc {
  max-width: 420px;
  text-align: center;
}
.n-pill {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  height: 40px;
  padding: 0 18px;
  border-radius: 12px;
  background: var(--accent-grad);
  color: #fff;
  font-weight: 650;
  font-size: 13.5px;
  box-shadow: 0 10px 22px -10px var(--accent-glow);
  font-family: var(--font);
}
.n-pill.ghost {
  background: transparent;
  color: inherit;
  border: 1px solid var(--n-line);
  box-shadow: none;
}
.n-pill.ghost:hover {
  background: var(--n-line);
}
.n-pill svg {
  width: 15px;
  height: 15px;
}
.n-bottom {
  flex-shrink: 0;
  height: 54px;
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 0 20px;
  background: var(--n-bar);
  border-top: 1px solid var(--n-line);
  backdrop-filter: blur(18px);
}
.n-bottom-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 34px;
  padding: 0 12px;
  border-radius: 10px;
  font-size: 12.5px;
  font-weight: 650;
  color: var(--n-text);
  opacity: 0.85;
  font-family: var(--font);
}
.n-bottom-btn:hover {
  background: var(--n-line);
  opacity: 1;
}
.n-bottom-btn:disabled {
  opacity: 0.3;
  pointer-events: none;
}
.n-bottom-btn svg {
  width: 15px;
  height: 15px;
}
.n-bottom-mid {
  flex: 1;
}
.n-bottom-mid .progress {
  background: var(--n-line);
  height: 5px;
}
</style>
