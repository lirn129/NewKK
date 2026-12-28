<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  AlertTriangle,
  ArrowLeft,
  ChevronLeft,
  ChevronRight,
  Columns2,
  Crop,
  Expand,
  Loader2,
  Maximize,
  Minimize,
  MoveVertical,
  RotateCw,
  Rows2,
  SkipBack,
  SkipForward,
  Square,
  WifiOff,
} from 'lucide-vue-next'
import { api, type Chapter, type ComicChapterInfo } from '../api'
import { useAppStore } from '../store'
import { clamp } from '../utils'

type Mode = 'scroll' | 'single' | 'double' | 'double-rtl'

interface PageState {
  url: string
  status: 'idle' | 'loading' | 'done' | 'error'
  error: string
  aspect: number
}

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const source = computed(() => String(route.params.source ?? ''))
const work = computed(() => String(route.params.work ?? ''))
const chapter = computed(() => String(route.params.chapter ?? '_'))
const chapterTitle = computed(() => String(route.query.ct || chapter.value || ''))
const workTitle = computed(() => String(route.query.wt || store.previewOf(source.value, work.value)?.title || ''))

const info = ref<ComicChapterInfo | null>(null)
const pages = reactive<PageState[]>([])
const opening = ref(true)
const error = ref('')
const currentPage = ref(0)
const mode = ref<Mode>(readStoredMode())
const crop = ref(store.settings.readerCrop === true)
const fitWidth = ref(false)
const chromeHidden = ref(false)
const fullscreen = ref(false)
const restoring = ref(false)
const scrollEl = ref<HTMLElement | null>(null)
const pageEls: (HTMLElement | null)[] = []
let observer: IntersectionObserver | null = null
let hideTimer: number | undefined
let saveTimer: number | undefined
let activeLoads = 0
const loadQueue: { index: number; preload: boolean }[] = []
let disposed = false
let lastOrientationCheck = 0

function readStoredMode(): Mode {
  const value = Number(store.settings.readerMode ?? 0)
  return (['scroll', 'single', 'double', 'double-rtl'][value] as Mode) ?? 'scroll'
}

const modeList: { key: Mode; label: string; icon: any }[] = [
  { key: 'scroll', label: '条漫滚动', icon: MoveVertical },
  { key: 'single', label: '单页', icon: Square },
  { key: 'double', label: '双页', icon: Columns2 },
  { key: 'double-rtl', label: '双页 · 日漫', icon: Rows2 },
]

const aspectOf = (index: number) => {
  const raw = info.value?.aspects?.[index] ?? 0
  if (raw > 0.05) return raw
  return 0.7
}

const total = computed(() => info.value?.count ?? 0)

const visibleIndices = computed(() => {
  const list = [currentPage.value]
  if (mode.value === 'double' || mode.value === 'double-rtl') {
    if (currentPage.value + 1 < total.value) list.push(currentPage.value + 1)
  }
  return list
})

const stagePages = computed(() => {
  const list = visibleIndices.value
  return mode.value === 'double-rtl' ? [...list].reverse() : list
})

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

function setPageRef(el: any, index: number) {
  pageEls[index] = el as HTMLElement | null
}

function pump() {
  while (activeLoads < 3 && loadQueue.length > 0) {
    const job = loadQueue.shift()!
    const state = pages[job.index]
    if (!state || state.status === 'done' || state.status === 'loading') continue
    if (!info.value) continue
    state.status = 'loading'
    state.error = ''
    activeLoads++
    api
      .comicPage(info.value.token, job.index, crop.value, job.preload)
      .then((result) => {
        state.url = result.url
        state.status = 'done'
        if (job.index === currentPage.value) scheduleSave()
      })
      .catch((e: any) => {
        state.status = 'error'
        state.error = e?.message ?? '图片加载失败'
      })
      .finally(() => {
        activeLoads--
        pump()
      })
  }
}

function loadPage(index: number, preload = false, priority = false) {
  if (index < 0 || index >= pages.length) return
  const state = pages[index]
  if (!state || state.status === 'done' || state.status === 'loading') return
  if (loadQueue.some((job) => job.index === index)) return
  if (priority) loadQueue.unshift({ index, preload })
  else loadQueue.push({ index, preload })
  pump()
}

function retryPage(index: number) {
  const state = pages[index]
  if (!state) return
  state.status = 'idle'
  state.error = ''
  state.url = ''
  loadPage(index, false, true)
}

function prefetchAround(center: number) {
  const preload = clamp(Number(store.settings.preloadPages ?? 3), 0, 8)
  if (mode.value === 'scroll') {
    for (let offset = 1; offset <= preload; offset++) {
      loadPage(center + offset, offset > 1)
      loadPage(center - offset, offset > 1)
    }
  } else {
    loadPage(center, false, true)
    if (mode.value === 'single') {
      for (let offset = 1; offset <= preload; offset++) {
        loadPage(center + offset, true)
        loadPage(center - offset, true)
      }
    } else {
      // Two-page spreads show `center` and `center + 1` together.
      loadPage(center + 1, false, true)
      for (let offset = 1; offset <= preload; offset++) {
        loadPage(center + 1 + 2 * offset, true)
        loadPage(center + 2 * offset, true)
        loadPage(center - 2 * offset, true)
        loadPage(center - 1 - 2 * offset, true)
      }
    }
  }
}

function setCurrent(index: number, scroll = false) {
  const next = clamp(index, 0, Math.max(0, total.value - 1))
  if (next === currentPage.value && !scroll) return
  currentPage.value = next
  prefetchAround(next)
  scheduleSave()
}

function scheduleSave() {
  if (restoring.value || !info.value) return
  window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => {
    void saveProgress().catch(() => undefined)
  }, 700)
}

async function saveProgress() {
  if (!info.value || total.value <= 0) return
  await api.saveComicProgress(source.value, work.value, chapter.value, chapterTitle.value, currentPage.value, total.value, chapter.value)
}

async function open() {
  opening.value = true
  error.value = ''
  info.value = null
  pages.splice(0, pages.length)
  pageEls.length = 0
  currentPage.value = 0
  try {
    const [progress, chapterInfo] = await Promise.all([
      api.chapterProgress(source.value, work.value, chapter.value).catch(() => null),
      api.openComicChapter(source.value, work.value, chapter.value, true),
    ])
    if (disposed) {
      void api.closeComicChapter(chapterInfo.token)
      return
    }
    info.value = chapterInfo
    for (let i = 0; i < chapterInfo.count; i++) {
      pages.push({ url: '', status: 'idle', error: '', aspect: aspectOf(i) })
    }
    const start = progress ? clamp(progress.pageIndex, 0, Math.max(0, chapterInfo.count - 1)) : 0
    restoring.value = true
    currentPage.value = start
    opening.value = false
    await nextTick()
    if (mode.value === 'scroll') setupObserver()
    prefetchAround(start)
    if (start > 0) {
      await nextTick()
      window.setTimeout(() => {
        pageEls[start]?.scrollIntoView({ block: 'start' })
        window.setTimeout(() => (restoring.value = false), 260)
      }, 60)
    } else {
      restoring.value = false
    }
  } catch (e: any) {
    opening.value = false
    error.value = e?.message ?? '章节加载失败'
  }
}

function teardownObserver() {
  observer?.disconnect()
  observer = null
}

function setupObserver() {
  teardownObserver()
  const root = scrollEl.value
  if (!root) return
  observer = new IntersectionObserver(
    (entries) => {
      let best: IntersectionObserverEntry | null = null
      for (const entry of entries) {
        const index = Number((entry.target as HTMLElement).dataset.index)
        if (Number.isNaN(index)) continue
        if (entry.isIntersecting) loadPage(index)
        const rootTop = root.getBoundingClientRect().top
        const distance = Math.abs(entry.boundingClientRect.top - rootTop)
        if (entry.isIntersecting && (!best || distance < Math.abs(best.boundingClientRect.top - rootTop))) best = entry
      }
      if (best) {
        const index = Number((best.target as HTMLElement).dataset.index)
        if (!Number.isNaN(index)) setCurrent(index)
      }
    },
    { root, rootMargin: '900px 0px', threshold: [0, 0.1, 0.5] },
  )
  for (const el of pageEls) if (el) observer.observe(el)
}

function onScroll() {
  hideChromeSoon()
}

function goPrev() {
  const step = mode.value === 'scroll' ? 1 : mode.value === 'single' ? 1 : 2
  if (currentPage.value <= 0) return
  setCurrent(Math.max(0, currentPage.value - step))
  if (mode.value === 'scroll') scrollToCurrent()
}

function goNext() {
  const step = mode.value === 'scroll' ? 1 : mode.value === 'single' ? 1 : 2
  if (currentPage.value >= total.value - 1) return
  setCurrent(Math.min(total.value - 1, currentPage.value + step))
  if (mode.value === 'scroll') scrollToCurrent()
}

function scrollToCurrent() {
  nextTick(() => pageEls[currentPage.value]?.scrollIntoView({ behavior: 'smooth', block: 'start' }))
}

function onStageClick(event: MouseEvent) {
  const target = event.currentTarget as HTMLElement
  const rect = target.getBoundingClientRect()
  const x = event.clientX - rect.left
  const ratio = x / rect.width
  const rtl = mode.value === 'double-rtl'
  if (ratio < 0.28) {
    if (rtl) goNext()
    else goPrev()
  } else if (ratio > 0.72) {
    if (rtl) goPrev()
    else goNext()
  } else {
    chromeHidden.value = !chromeHidden.value
  }
}

function switchMode(next: Mode) {
  if (mode.value === next) return
  mode.value = next
  const index = ['scroll', 'single', 'double', 'double-rtl'].indexOf(next)
  void store.updateSettings({ readerMode: index }).catch(() => undefined)
  teardownObserver()
  nextTick(() => {
    if (next === 'scroll') {
      setupObserver()
      scrollToCurrent()
    } else if (scrollEl.value) {
      scrollEl.value.scrollTop = 0
    }
    prefetchAround(currentPage.value)
  })
}

function cycleMode() {
  const index = ['scroll', 'single', 'double', 'double-rtl'].indexOf(mode.value)
  switchMode(['scroll', 'single', 'double', 'double-rtl'][(index + 1) % 4] as Mode)
}

async function toggleCrop() {
  crop.value = !crop.value
  void store.updateSettings({ readerCrop: crop.value }).catch(() => undefined)
  if (!info.value) return
  loadQueue.length = 0
  for (const page of pages) {
    page.url = ''
    page.status = 'idle'
    page.error = ''
  }
  prefetchAround(currentPage.value)
}

function hideChromeSoon() {
  if (hideTimer) window.clearTimeout(hideTimer)
  chromeHidden.value = false
  hideTimer = window.setTimeout(() => {
    chromeHidden.value = true
  }, 3200)
}

async function toggleFullscreen() {
  try {
    const win = getCurrentWindow()
    fullscreen.value = !fullscreen.value
    await win.setFullscreen(fullscreen.value)
  } catch {
    fullscreen.value = !fullscreen.value
  }
}

function goChapter(target: Chapter | null) {
  if (!target) return
  router.replace({
    name: 'comic-reader',
    params: { source: source.value, work: work.value, chapter: target.id },
    query: { ct: target.title || '', wt: workTitle.value },
  })
}

function exitReader() {
  if (window.history.length > 1) router.back()
  else router.push({ name: 'work', params: { source: source.value, id: work.value } })
}

function onKey(event: KeyboardEvent) {
  const key = event.key
  if (key === 'ArrowLeft') {
    event.preventDefault()
    if (mode.value === 'double-rtl') goNext()
    else goPrev()
  } else if (key === 'ArrowRight') {
    event.preventDefault()
    if (mode.value === 'double-rtl') goPrev()
    else goNext()
  } else if (key === 'ArrowUp' || key === 'PageUp') {
    if (mode.value !== 'scroll') {
      event.preventDefault()
      goPrev()
    }
  } else if (key === 'ArrowDown' || key === 'PageDown' || key === ' ') {
    if (mode.value !== 'scroll') {
      event.preventDefault()
      goNext()
    }
  } else if (key === 'Home') {
    setCurrent(0)
    if (mode.value === 'scroll') scrollToCurrent()
  } else if (key === 'End') {
    setCurrent(total.value - 1)
    if (mode.value === 'scroll') scrollToCurrent()
  } else if (key === 'm' || key === 'M') {
    cycleMode()
  } else if (key === 'c' || key === 'C') {
    void toggleCrop()
  } else if (key === 'f' || key === 'F') {
    void toggleFullscreen()
  } else if (key === 'Escape' && !document.fullscreenElement && mode.value !== 'scroll') {
    exitReader()
  }
  hideChromeSoon()
}

watch(
  () => [source.value, work.value, chapter.value] as const,
  (next, prev) => {
    if (prev && (next[0] !== prev[0] || next[1] !== prev[1] || next[2] !== prev[2])) {
      void flushProgress()
      void open()
    }
  },
)

watch(
  () => pages.length,
  () => nextTick(() => {
    if (mode.value === 'scroll') setupObserver()
  }),
)

async function flushProgress() {
  window.clearTimeout(saveTimer)
  if (info.value) {
    try {
      await saveProgress()
    } catch {
      /* ignore */
    }
    try {
      await api.closeComicChapter(info.value.token)
    } catch {
      /* ignore */
    }
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKey)
  window.addEventListener('mousemove', hideChromeSoon)
  hideChromeSoon()
  void open()
})

onBeforeUnmount(() => {
  disposed = true
  window.removeEventListener('keydown', onKey)
  window.removeEventListener('mousemove', hideChromeSoon)
  window.clearTimeout(hideTimer)
  teardownObserver()
  void flushProgress()
})
</script>

<template>
  <div class="reader" @mousemove="hideChromeSoon">
    <!-- Top bar -->
    <header class="r-top" :class="{ hidden: chromeHidden }">
      <div class="r-top-left">
        <button class="r-btn" title="返回" @click="exitReader"><ArrowLeft /></button>
        <div class="r-titles">
          <div class="r-work ellipsis">{{ workTitle || '阅读' }}</div>
          <div class="r-chapter ellipsis">
            {{ chapterTitle }}
            <span v-if="info?.offline" class="r-offline"><WifiOff /> 离线</span>
          </div>
        </div>
      </div>

      <div v-if="info" class="r-top-center">
        <span class="r-indicator">{{ currentPage + 1 }} <i>/</i> {{ total }}</span>
      </div>

      <div class="r-top-right">
        <div class="r-modes">
          <button
            v-for="item in modeList"
            :key="item.key"
            class="r-mode"
            :class="{ active: mode === item.key }"
            :title="item.label"
            @click="switchMode(item.key)"
          >
            <component :is="item.icon" />
          </button>
        </div>
        <button v-if="mode === 'single'" class="r-btn" :class="{ on: fitWidth }" title="适合宽度" @click="fitWidth = !fitWidth">
          <Expand />
        </button>
        <button class="r-btn" :class="{ on: crop }" title="裁剪白边 (C)" @click="toggleCrop"><Crop /></button>
        <button class="r-btn" title="全屏 (F)" @click="toggleFullscreen">
          <Minimize v-if="fullscreen" />
          <Maximize v-else />
        </button>
      </div>
    </header>

    <!-- Opening -->
    <div v-if="opening" class="r-center">
      <span class="spinner spinner-lg" />
      <span>正在加载章节…</span>
    </div>

    <!-- Error -->
    <div v-else-if="error && !info" class="r-center r-error">
      <AlertTriangle style="width: 34px; height: 34px; color: #fb7185" />
      <div class="r-error-title">章节加载失败</div>
      <div class="r-error-desc">{{ error }}</div>
      <div class="row gap-10">
        <button class="r-pill-btn" @click="open"><RotateCw /> 重试</button>
        <button class="r-pill-btn ghost" @click="exitReader"><ArrowLeft /> 返回</button>
      </div>
    </div>

    <!-- Scroll mode -->
    <template v-else-if="info && mode === 'scroll'">
      <div ref="scrollEl" class="r-scroll" @scroll.passive="onScroll">
        <div
          v-for="(page, index) in pages"
          :key="index"
          :ref="(el) => setPageRef(el, index)"
          class="r-page-scroll"
          :data-index="index"
        >
          <img
            v-if="page.url"
            :src="page.url"
            :alt="`第 ${index + 1} 页`"
            draggable="false"
            decoding="async"
            @click="chromeHidden = !chromeHidden"
          />
          <div
            v-else
            class="r-placeholder"
            :style="{ aspectRatio: `${aspectOf(index)}` }"
            @click="page.status === 'error' ? retryPage(index) : undefined"
          >
            <template v-if="page.status === 'error'">
              <AlertTriangle />
              <span>{{ page.error || '加载失败' }}</span>
              <span class="r-retry">点击重试</span>
            </template>
            <template v-else>
              <span class="spinner" />
              <span>第 {{ index + 1 }} 页</span>
            </template>
          </div>
        </div>

        <div class="r-end">
          <div class="r-end-text">本章已读完</div>
          <div class="r-end-actions">
            <button v-if="prevChapter" class="r-pill-btn ghost" @click="goChapter(prevChapter)"><SkipBack /> 上一话</button>
            <button class="r-pill-btn ghost" @click="exitReader"><ArrowLeft /> 返回详情</button>
            <button v-if="nextChapter" class="r-pill-btn" @click="goChapter(nextChapter)">下一话 <SkipForward /></button>
          </div>
        </div>
      </div>
    </template>

    <!-- Paged modes -->
    <template v-else-if="info">
      <div class="r-stage" @click="onStageClick">
        <div class="r-spread" :class="{ rtl: mode === 'double-rtl', single: mode === 'single', wide: fitWidth && mode === 'single' }">
          <div
            v-for="index in stagePages"
            :key="index"
            class="r-stage-page"
            :style="mode === 'single' && fitWidth ? undefined : { aspectRatio: `${aspectOf(index)}` }"
          >
            <img
              v-if="pages[index]?.url"
              :src="pages[index].url"
              :alt="`第 ${index + 1} 页`"
              draggable="false"
              :class="{ contain: fitWidth && mode === 'single' }"
            />
            <div
              v-else
              class="r-placeholder r-placeholder-stage"
              @click.stop="pages[index]?.status === 'error' ? retryPage(index) : undefined"
            >
              <template v-if="pages[index]?.status === 'error'">
                <AlertTriangle />
                <span>{{ pages[index].error || '加载失败' }}</span>
                <span class="r-retry">点击重试</span>
              </template>
              <template v-else>
                <span class="spinner" />
                <span>第 {{ index + 1 }} 页</span>
              </template>
            </div>
          </div>
        </div>

        <button class="r-edge left" title="上一页" @click.stop="goPrev"><ChevronLeft /></button>
        <button class="r-edge right" title="下一页" @click.stop="goNext"><ChevronRight /></button>
      </div>

      <footer class="r-bottom" :class="{ hidden: chromeHidden }">
        <div class="r-bottom-inner">
          <button class="r-btn" :disabled="currentPage <= 0" @click="goPrev"><ChevronLeft /></button>
          <input
            class="r-slider"
            type="range"
            min="0"
            :max="Math.max(0, total - 1)"
            :value="currentPage"
            :style="{ '--pct': `${total > 1 ? (currentPage / (total - 1)) * 100 : 0}%` }"
            @input="setCurrent(Number(($event.target as HTMLInputElement).value))"
          />
          <button class="r-btn" :disabled="currentPage >= total - 1" @click="goNext"><ChevronRight /></button>
          <span class="r-bottom-count">{{ currentPage + 1 }} / {{ total }}</span>
        </div>
      </footer>
    </template>
  </div>
</template>

<style scoped>
.reader {
  position: relative;
  height: 100%;
  width: 100%;
  background: #05060a;
  color: #e9ebf5;
  overflow: hidden;
  user-select: none;
}

.r-top {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  z-index: 30;
  height: 64px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 0 16px;
  background: linear-gradient(to bottom, rgba(5, 6, 10, 0.9) 0%, rgba(5, 6, 10, 0.55) 60%, transparent 100%);
  transition: opacity 0.3s var(--ease), transform 0.3s var(--ease);
}
.r-top.hidden {
  opacity: 0;
  transform: translateY(-10px);
  pointer-events: none;
}
.r-top-left {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  flex: 1;
}
.r-titles {
  min-width: 0;
}
.r-work {
  font-size: 13.5px;
  font-weight: 700;
  color: #fff;
  line-height: 1.3;
}
.r-chapter {
  font-size: 11.5px;
  color: rgba(233, 235, 245, 0.62);
  margin-top: 1px;
  display: flex;
  align-items: center;
  gap: 8px;
}
.r-offline {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  color: #34d399;
  font-weight: 600;
}
.r-offline svg {
  width: 11px;
  height: 11px;
}
.r-top-center {
  position: absolute;
  left: 50%;
  transform: translateX(-50%);
}
.r-indicator {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 30px;
  padding: 0 14px;
  border-radius: 99px;
  background: rgba(255, 255, 255, 0.1);
  border: 1px solid rgba(255, 255, 255, 0.1);
  backdrop-filter: blur(14px);
  font-size: 13px;
  font-weight: 700;
  color: #fff;
  font-variant-numeric: tabular-nums;
}
.r-indicator i {
  font-style: normal;
  opacity: 0.45;
  margin: 0 2px;
}
.r-top-right {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.r-modes {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 3px;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.08);
  border: 1px solid rgba(255, 255, 255, 0.08);
  margin-right: 4px;
}
.r-mode {
  width: 34px;
  height: 32px;
  border-radius: 9px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: rgba(233, 235, 245, 0.65);
  transition: all 0.2s;
}
.r-mode:hover {
  color: #fff;
  background: rgba(255, 255, 255, 0.08);
}
.r-mode.active {
  background: var(--accent-grad);
  color: #fff;
  box-shadow: 0 6px 14px -6px var(--accent-glow);
}
.r-mode svg {
  width: 16px;
  height: 16px;
}
.r-btn {
  width: 36px;
  height: 36px;
  border-radius: 11px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: rgba(233, 235, 245, 0.78);
  transition: all 0.2s;
  flex-shrink: 0;
}
.r-btn:hover {
  background: rgba(255, 255, 255, 0.1);
  color: #fff;
}
.r-btn:disabled {
  opacity: 0.3;
  pointer-events: none;
}
.r-btn.on {
  background: var(--accent-soft);
  color: var(--accent-2);
}
.r-btn svg {
  width: 18px;
  height: 18px;
}

.r-center {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  color: rgba(233, 235, 245, 0.6);
  font-size: 13.5px;
}
.r-error-title {
  font-size: 18px;
  font-weight: 700;
  color: #fff;
}
.r-error-desc {
  max-width: 420px;
  text-align: center;
  color: rgba(233, 235, 245, 0.6);
}
.r-pill-btn {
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
  transition: all 0.2s;
}
.r-pill-btn:hover {
  filter: brightness(1.08);
  transform: translateY(-1px);
}
.r-pill-btn.ghost {
  background: rgba(255, 255, 255, 0.1);
  box-shadow: none;
  border: 1px solid rgba(255, 255, 255, 0.14);
}
.r-pill-btn svg {
  width: 15px;
  height: 15px;
}

.r-scroll {
  height: 100%;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 0 0 1px;
  scroll-behavior: auto;
  background: #05060a;
}
.r-page-scroll {
  width: 100%;
  display: flex;
  justify-content: center;
  background: #05060a;
  min-height: 40px;
  scroll-margin-top: 64px;
}
.r-page-scroll img {
  display: block;
  width: auto;
  height: auto;
  max-width: min(100%, 1000px);
  object-fit: contain;
  margin: 0 auto;
  background: #0a0b12;
}
.r-placeholder {
  width: min(100%, 760px);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: rgba(233, 235, 245, 0.45);
  font-size: 12.5px;
  background: repeating-linear-gradient(135deg, rgba(255, 255, 255, 0.025) 0 12px, transparent 12px 24px), #090a11;
  max-height: 140vh;
}
.r-placeholder svg {
  width: 28px;
  height: 28px;
  color: #fb7185;
}
.r-placeholder .spinner {
  border-color: rgba(255, 255, 255, 0.12);
  border-top-color: var(--accent);
}
.r-retry {
  color: var(--accent-2);
  font-weight: 650;
}
.r-end {
  padding: 46px 20px 80px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 16px;
}
.r-end-text {
  font-size: 13px;
  color: rgba(233, 235, 245, 0.4);
  letter-spacing: 0.16em;
}
.r-end-actions {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  justify-content: center;
}

.r-stage {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 70px 48px 66px;
  overflow: hidden;
}
.r-spread {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0;
  max-width: 100%;
  max-height: 100%;
  height: 100%;
}
.r-spread.rtl {
  flex-direction: row-reverse;
}
.r-stage-page {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 100%;
  max-height: 100%;
  min-width: 0;
  position: relative;
}
.r-stage-page img {
  display: block;
  max-height: 100%;
  max-width: 100%;
  width: auto;
  height: auto;
  object-fit: contain;
  margin: 0 auto;
  border-radius: 2px;
  box-shadow: 0 20px 60px -20px rgba(0, 0, 0, 0.9);
}
.r-spread.rtl .r-stage-page:first-child img {
  margin-right: 0;
}
.r-spread.rtl .r-stage-page:last-child img {
  margin-left: 0;
}
.r-spread:not(.single) .r-stage-page {
  flex: 1 1 0;
}
.r-spread.single .r-stage-page {
  max-width: 100%;
}
.r-spread.single.wide .r-stage-page {
  width: 100%;
  height: auto;
  max-height: none;
  overflow: auto;
  align-items: flex-start;
}
.r-spread.single.wide .r-stage-page img.contain {
  width: 100%;
  max-width: none;
  height: auto;
  max-height: none;
}
.r-placeholder-stage {
  height: 100%;
  width: 100%;
  max-height: 100%;
  aspect-ratio: auto;
  border-radius: 6px;
}
.r-edge {
  position: absolute;
  top: 50%;
  transform: translateY(-50%);
  width: 44px;
  height: 68px;
  border-radius: 14px;
  background: rgba(255, 255, 255, 0.06);
  border: 1px solid rgba(255, 255, 255, 0.08);
  color: rgba(233, 235, 245, 0.66);
  display: flex;
  align-items: center;
  justify-content: center;
  backdrop-filter: blur(12px);
  transition: all 0.2s;
  opacity: 0.55;
  z-index: 5;
}
.r-edge:hover {
  opacity: 1;
  background: rgba(255, 255, 255, 0.14);
  color: #fff;
}
.r-edge.left {
  left: 10px;
}
.r-edge.right {
  right: 10px;
}
.r-edge svg {
  width: 22px;
  height: 22px;
}

.r-bottom {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 30;
  padding: 30px 20px 16px;
  background: linear-gradient(to top, rgba(5, 6, 10, 0.9), transparent);
  transition: opacity 0.3s var(--ease), transform 0.3s var(--ease);
}
.r-bottom.hidden {
  opacity: 0;
  transform: translateY(10px);
  pointer-events: none;
}
.r-bottom-inner {
  max-width: 760px;
  margin: 0 auto;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 12px;
  border-radius: 16px;
  background: rgba(16, 18, 30, 0.72);
  border: 1px solid rgba(255, 255, 255, 0.08);
  backdrop-filter: blur(20px);
}
.r-slider {
  flex: 1;
  -webkit-appearance: none;
  appearance: none;
  height: 5px;
  border-radius: 99px;
  background: linear-gradient(to right, var(--accent) 0%, var(--accent) var(--pct, 0%), rgba(255, 255, 255, 0.15) var(--pct, 0%));
  outline: none;
  cursor: pointer;
}
.r-slider::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: #fff;
  border: 3px solid var(--accent);
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.5);
}
.r-bottom-count {
  font-size: 12px;
  font-weight: 700;
  color: rgba(233, 235, 245, 0.75);
  font-variant-numeric: tabular-nums;
  min-width: 62px;
  text-align: right;
}
</style>
