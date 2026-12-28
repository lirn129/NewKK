<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type Hls from 'hls.js'
import {
  AlertTriangle,
  ArrowLeft,
  Check,
  ChevronRight,
  Download,
  Gauge,
  Layers,
  ListVideo,
  Loader2,
  Maximize,
  Minimize,
  Pause,
  Play,
  RotateCcw,
  RotateCw,
  SkipForward,
  Volume2,
  VolumeX,
  WifiOff,
} from 'lucide-vue-next'
import { api, coverFallback, openExternal, type Chapter, type PlaybackInfo, type VideoLinesInfo } from '../api'
import { useAppStore } from '../store'
import { clamp, errorText, formatDuration } from '../utils'

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const source = computed(() => String(route.params.source ?? ''))
const work = computed(() => String(route.params.work ?? ''))
const chapter = computed(() => String(route.params.chapter ?? '_'))
const chapterTitle = computed(() => String(route.query.ct || ''))
const workTitle = computed(() => String(route.query.wt || store.previewOf(source.value, work.value)?.title || ''))

const videoEl = ref<HTMLVideoElement | null>(null)
const stageEl = ref<HTMLElement | null>(null)
const lines = ref<VideoLinesInfo | null>(null)
const currentLine = ref(0)
const playback = ref<PlaybackInfo | null>(null)
const offlineMode = ref(false)

const loadingLines = ref(true)
const loadingPlayback = ref(false)
const error = ref('')
const webOnly = ref('')

const playing = ref(false)
const waiting = ref(false)
const currentTime = ref(0)
const duration = ref(0)
const buffered = ref(0)
const volume = ref(Number(localStorage.getItem('park.volume') ?? 1))
const muted = ref(volume.value === 0)
const rate = ref(Number(store.settings.videoSpeed ?? 1) || 1)
const fullscreen = ref(false)
const controlsHidden = ref(false)
const showEpisodes = ref(false)
const showLines = ref(false)
const ended = ref(false)
const resumeAt = ref(0)
const showResumePrompt = ref(false)
let shouldAutoplay = false

let hls: Hls | null = null
let hlsCtor: typeof import('hls.js').default | null = null

// hls.js is ~500KB; load it only when an actual HLS stream needs playback.
async function ensureHls() {
  if (hlsCtor) return hlsCtor
  try {
    hlsCtor = (await import('hls.js')).default
  } catch {
    hlsCtor = null
  }
  return hlsCtor
}
let hideTimer: number | undefined
let progressTimer: number | undefined
let lastSaved = 0
let disposed = false
let retried = 0

const chapters = computed<Chapter[]>(() => {
  const detail = store.previewOf(source.value, work.value)
  const list = (detail as any)?.chapters
  return Array.isArray(list) ? (list as Chapter[]) : []
})
const chapterIndex = computed(() => chapters.value.findIndex((c) => c.id === chapter.value))
const nextChapter = computed(() =>
  chapterIndex.value >= 0 && chapterIndex.value < chapters.value.length - 1 ? chapters.value[chapterIndex.value + 1] : null,
)
const prevChapter = computed(() => (chapterIndex.value > 0 ? chapters.value[chapterIndex.value - 1] : null))
const currentLabel = computed(() => chapterTitle.value || (chapter.value === '_' ? '正片' : chapter.value))
const lineLabel = computed(() => {
  const option = lines.value?.options?.[currentLine.value]
  return option?.label || '默认线路'
})
const previewDetail = computed(() => store.previewOf(source.value, work.value))

// Quick download of the current episode using the currently selected line.
const downloadBusy = ref(false)
const downloadInfoState = ref<{ status: number; completed: Set<string>; chapters: Set<string> } | null>(null)
const isCurrentDownloaded = computed(
  () => offlineMode.value || downloadInfoState.value?.completed.has(chapter.value) === true,
)
const isCurrentQueued = computed(
  () =>
    !isCurrentDownloaded.value &&
    downloadInfoState.value !== null &&
    [0, 1].includes(Number(downloadInfoState.value.status)) &&
    downloadInfoState.value.chapters.has(chapter.value),
)
const downloadTitle = computed(() => {
  if (isCurrentDownloaded.value) return '本集已下载，可离线播放'
  if (isCurrentQueued.value) return '本集已加入下载队列，可在「下载」页查看进度'
  if (downloadBusy.value) return '正在加入下载队列…'
  if (!lines.value || lines.value.options.length === 0) return '当前没有可下载的视频线路'
  return '下载当前视频（使用当前选中的线路）'
})

function stringSet(value: unknown): Set<string> {
  return new Set(Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : [])
}

async function refreshDownloadState() {
  try {
    const info = await api.downloadInfo(source.value, work.value)
    if (!info) {
      downloadInfoState.value = null
      return
    }
    downloadInfoState.value = {
      status: Number(info.status ?? 0),
      completed: stringSet(info.completed),
      chapters: stringSet(Array.isArray(info.chapters) ? info.chapters.map((c: any) => c?.id) : []),
    }
  } catch {
    downloadInfoState.value = null
  }
}

async function downloadCurrent() {
  if (downloadBusy.value || isCurrentDownloaded.value || isCurrentQueued.value) return
  const info = lines.value
  if (!info || info.options.length === 0) {
    store.toast('当前没有可下载的视频线路', 'error')
    return
  }
  downloadBusy.value = true
  try {
    const detail = previewDetail.value
    const detailAny = detail as Record<string, any> | undefined
    const detailChapters = Array.isArray(detailAny?.chapters) ? detailAny!.chapters : []
    const singleChapterId =
      detailChapters.length === 0 && typeof detailAny?.singleChapterId === 'string' && detailAny.singleChapterId
        ? detailAny.singleChapterId
        : null
    await api.downloadAdd({
      source: source.value,
      work: work.value,
      title: detail?.title || workTitle.value || currentLabel.value || '视频',
      media: 'video',
      domain: detail?.category || store.siteMap.get(source.value)?.category || 'other',
      cover: detail ? coverFallback(detail as any) || null : null,
      singleChapterId,
      chapters: [
        {
          id: chapter.value,
          title: currentLabel.value || (chapterIndex.value >= 0 ? `第 ${chapterIndex.value + 1} 集` : '正片'),
        },
      ],
      videoLineIndex: currentLine.value,
    })
    store.toast('已加入下载队列，可在「下载」页查看进度', 'success')
    await refreshDownloadState()
  } catch (e) {
    store.toast(errorText(e), 'error')
  } finally {
    downloadBusy.value = false
  }
}

const seekPercent = computed(() => (duration.value > 0 ? clamp((currentTime.value / duration.value) * 100, 0, 100) : 0))
const bufferPercent = computed(() => (duration.value > 0 ? clamp((buffered.value / duration.value) * 100, 0, 100) : 0))
const isHlsUrl = computed(() => !!playback.value && /\.m3u8($|\?)/i.test(playback.value.url))

const speeds = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2]

function destroyHls() {
  if (hls) {
    try {
      hls.destroy()
    } catch {
      /* ignore */
    }
    hls = null
  }
}

function teardownMedia() {
  destroyHls()
  const video = videoEl.value
  if (video) {
    try {
      video.pause()
      video.removeAttribute('src')
      video.load()
    } catch {
      /* ignore */
    }
  }
}

async function stopSession() {
  destroyHls()
  const current = playback.value
  playback.value = null
  if (current?.sid) {
    try {
      await api.stopVideo(current.sid)
    } catch {
      /* ignore */
    }
  }
}

async function loadLines(autoPlay = true) {
  loadingLines.value = true
  error.value = ''
  webOnly.value = ''
  shouldAutoplay = autoPlay
  try {
    const result = await api.videoLines(source.value, work.value, chapter.value)
    lines.value = result
    if (result.options.length === 0) {
      if (result.web) {
        webOnly.value = result.web
      } else {
        error.value = '没有找到可播放的视频线路'
      }
      loadingLines.value = false
      return
    }
    const preferred = result.options.findIndex((o) => o.preferred)
    currentLine.value = preferred >= 0 ? preferred : 0
    loadingLines.value = false
    await startPlayback()
  } catch (e: any) {
    loadingLines.value = false
    error.value = e?.message ?? '获取播放线路失败'
  }
}

async function startPlayback() {
  if (!lines.value) return
  loadingPlayback.value = true
  error.value = ''
  waiting.value = true
  ended.value = false
  await stopSession()
  try {
    const progress = await api.chapterProgress(source.value, work.value, chapter.value).catch(() => null)
    const info = await api.playVideo(source.value, work.value, chapter.value, lines.value.id, currentLine.value, true)
    if (disposed) {
      void api.stopVideo(info.sid)
      return
    }
    playback.value = info
    offlineMode.value = info.offline
    resumeAt.value = progress?.position && progress.position > 5 ? progress.position : 0
    loadingPlayback.value = false
    await nextTick()
    await attachMedia()
  } catch (e: any) {
    loadingPlayback.value = false
    waiting.value = false
    error.value = e?.message ?? '播放失败'
  }
}

async function attachMedia() {
  const video = videoEl.value
  const info = playback.value
  if (!video || !info) return
  destroyHls()
  retried = 0
  const url = info.url
  const onReady = () => {
    if (disposed) return
    waiting.value = false
    video.playbackRate = rate.value
    if (resumeAt.value > 0 && resumeAt.value < (video.duration || Infinity) - 5) {
      try {
        video.currentTime = resumeAt.value
      } catch {
        /* ignore */
      }
      showResumePrompt.value = true
      playing.value = false
      return
    }
    if (shouldAutoplay) {
      void video.play().catch(() => {
        playing.value = false
      })
    }
  }
  if (/\.m3u8($|\?)/i.test(url) || isHlsUrl.value) {
    const Hls = await ensureHls()
    if (disposed || playback.value !== info) return
    if (Hls && Hls.isSupported()) {
      hls = new Hls({
        enableWorker: true,
        lowLatencyMode: false,
        backBufferLength: 60,
      })
      hls.loadSource(url)
      hls.attachMedia(video)
      hls.on(Hls.Events.MANIFEST_PARSED, onReady)
      hls.on(Hls.Events.ERROR, (_event, data) => {
        if (!data.fatal) return
        if (data.type === Hls.ErrorTypes.MEDIA_ERROR && retried < 1) {
          retried++
          hls?.recoverMediaError()
          return
        }
        waiting.value = false
        error.value = '视频流加载失败，请尝试切换线路或重试'
      })
    } else if (video.canPlayType('application/vnd.apple.mpegurl')) {
      video.src = url
      video.addEventListener('loadedmetadata', onReady, { once: true })
    } else {
      error.value = '当前环境不支持 HLS 播放'
      waiting.value = false
    }
  } else {
    video.src = url
    video.addEventListener('loadedmetadata', onReady, { once: true })
  }
  try {
    video.volume = muted.value ? 0 : volume.value
  } catch {
    /* ignore */
  }
}

function retry() {
  if (lines.value) {
    void startPlayback()
  } else {
    void loadLines(true)
  }
}

function togglePlay() {
  const video = videoEl.value
  if (!video || !playback.value) return
  if (ended.value) {
    video.currentTime = 0
    ended.value = false
  }
  if (video.paused) void video.play().catch(() => undefined)
  else video.pause()
}

function resumeFromStart() {
  const video = videoEl.value
  showResumePrompt.value = false
  if (!video) return
  video.currentTime = 0
  void video.play().catch(() => undefined)
}

function resumeContinue() {
  const video = videoEl.value
  showResumePrompt.value = false
  if (video) void video.play().catch(() => undefined)
}

function seekBy(delta: number) {
  const video = videoEl.value
  if (!video || !duration.value) return
  video.currentTime = clamp(video.currentTime + delta, 0, duration.value)
  showResumePrompt.value = false
}

function onSeekInput(event: Event) {
  const value = Number((event.target as HTMLInputElement).value)
  const video = videoEl.value
  if (!video || !duration.value) return
  const target = (value / 100) * duration.value
  video.currentTime = target
  currentTime.value = target
  showResumePrompt.value = false
}

function setVolume(value: number) {
  const next = clamp(value, 0, 1)
  volume.value = next
  muted.value = next === 0
  const video = videoEl.value
  if (video) video.volume = next
  localStorage.setItem('park.volume', String(next))
}

function toggleMute() {
  const video = videoEl.value
  if (!video) return
  if (muted.value || volume.value === 0) {
    const next = volume.value === 0 ? 0.8 : volume.value
    volume.value = next
    muted.value = false
    video.volume = next
    video.muted = false
  } else {
    muted.value = true
    video.muted = true
  }
}

function onVideoVolumeChange() {
  const video = videoEl.value
  if (!video) return
  volume.value = video.volume
  muted.value = video.muted
}

function setSpeed(value: number) {
  rate.value = value
  if (videoEl.value) videoEl.value.playbackRate = value
  void store.updateSettings({ videoSpeed: value }).catch(() => undefined)
  showSpeedMenu.value = false
}
const showSpeedMenu = ref(false)

function selectLine(index: number) {
  if (index === currentLine.value) {
    showLines.value = false
    return
  }
  const resume = currentTime.value
  currentLine.value = index
  showLines.value = false
  void startPlayback().then(() => {
    resumeAt.value = resume > 5 ? resume : 0
  })
}

function switchChapter(target: Chapter | null) {
  if (!target) return
  showEpisodes.value = false
  void flushProgress()
  router.replace({
    name: 'video-player',
    params: { source: source.value, work: work.value, chapter: target.id },
    query: { ct: target.title || '', wt: workTitle.value },
  })
}

function exitPlayer() {
  if (document.fullscreenElement) void document.exitFullscreen().catch(() => undefined)
  if (window.history.length > 1) router.back()
  else router.push({ name: 'work', params: { source: source.value, id: work.value } })
}

async function toggleFullscreen() {
  try {
    fullscreen.value = !fullscreen.value
    await getCurrentWindow().setFullscreen(fullscreen.value)
  } catch {
    if (stageEl.value) {
      if (document.fullscreenElement) await document.exitFullscreen().catch(() => undefined)
      else await stageEl.value.requestFullscreen?.().catch(() => undefined)
    }
  }
}

function showControls() {
  controlsHidden.value = false
  if (hideTimer) window.clearTimeout(hideTimer)
  if (playing.value && !showEpisodes.value && !showLines.value) {
    hideTimer = window.setTimeout(() => (controlsHidden.value = true), 3200)
  }
}

function onStageClick() {
  if (showResumePrompt.value || error.value || webOnly.value) return
  togglePlay()
}

function onVideoClick(event: MouseEvent) {
  event.stopPropagation()
  onStageClick()
}

function onLoadedMetadata() {
  const video = videoEl.value
  if (!video) return
  duration.value = Number.isFinite(video.duration) ? video.duration : 0
}

let timeUpdateFrame = 0

function applyTimeUpdate() {
  timeUpdateFrame = 0
  const video = videoEl.value
  if (!video) return
  currentTime.value = video.currentTime
  if (duration.value > 0 && video.currentTime >= duration.value - 1) {
    // ended handler handles this
  }
  if (video.buffered.length > 0) {
    const end = video.buffered.end(video.buffered.length - 1)
    if (Math.abs(end - buffered.value) > 0.05) buffered.value = end
  }
}

function onTimeUpdate() {
  if (timeUpdateFrame) return
  timeUpdateFrame = requestAnimationFrame(applyTimeUpdate)
}

function onPlaying() {
  playing.value = true
  waiting.value = false
  showResumePrompt.value = false
  showControls()
}

function onPause() {
  playing.value = false
  controlsHidden.value = false
  if (progressTimer) window.clearInterval(progressTimer)
  progressTimer = undefined
  void saveProgress(true)
}

async function saveProgress(force = false) {
  const video = videoEl.value
  if (!video || !playback.value) return
  const seconds = Math.floor(video.currentTime || 0)
  if (!force && Math.abs(seconds - lastSaved) < 4) return
  lastSaved = seconds
  const total = duration.value > 0 ? Math.floor(duration.value) : null
  try {
    await api.saveVideoProgress(source.value, work.value, chapter.value, currentLabel.value, seconds, total)
  } catch {
    /* ignore */
  }
}

async function flushProgress() {
  if (progressTimer) window.clearInterval(progressTimer)
  progressTimer = undefined
  await saveProgress(true)
}

function onEnded() {
  playing.value = false
  controlsHidden.value = false
  void saveProgress(true)
  if (store.settings.videoAutoNext === true && nextChapter.value) {
    window.setTimeout(() => {
      if (!disposed && currentTime.value >= duration.value - 1) switchChapter(nextChapter.value)
    }, 600)
    return
  }
  ended.value = true
}

function onWaiting() {
  waiting.value = true
}
function onCanPlay() {
  waiting.value = false
}
function onVideoError() {
  if (!playback.value) return
  waiting.value = false
  error.value = '视频加载失败，请尝试切换线路或重试'
}

function onKey(event: KeyboardEvent) {
  const key = event.key
  if (key === ' ' || key === 'k' || key === 'K') {
    event.preventDefault()
    togglePlay()
  } else if (key === 'ArrowLeft') {
    event.preventDefault()
    seekBy(-5)
  } else if (key === 'ArrowRight') {
    event.preventDefault()
    seekBy(5)
  } else if (key === 'ArrowUp') {
    event.preventDefault()
    setVolume(volume.value + 0.05)
  } else if (key === 'ArrowDown') {
    event.preventDefault()
    setVolume(volume.value - 0.05)
  } else if (key === 'f' || key === 'F') {
    event.preventDefault()
    void toggleFullscreen()
  } else if (key === 'm' || key === 'M') {
    toggleMute()
  } else if (key === 'Escape' && !document.fullscreenElement) {
    if (showEpisodes.value) showEpisodes.value = false
    else if (showLines.value) showLines.value = false
  }
  showControls()
}

watch(
  () => [source.value, work.value, chapter.value],
  async (next, prev) => {
    if (prev && (next[0] !== prev[0] || next[1] !== prev[1] || next[2] !== prev[2])) {
      await stopSession()
      resetState()
      void refreshDownloadState()
      void loadLines(true)
    }
  },
)

function resetState() {
  lines.value = null
  playback.value = null
  error.value = ''
  webOnly.value = ''
  playing.value = false
  waiting.value = false
  currentTime.value = 0
  duration.value = 0
  buffered.value = 0
  ended.value = false
  showResumePrompt.value = false
  showEpisodes.value = false
  showLines.value = false
  showSpeedMenu.value = false
  resumeAt.value = 0
  lastSaved = 0
}

onMounted(() => {
  window.addEventListener('keydown', onKey)
  progressTimer = window.setInterval(() => {
    if (playing.value) void saveProgress()
  }, 5000)
  void loadLines(true)
  void refreshDownloadState()
})

onBeforeUnmount(() => {
  disposed = true
  window.removeEventListener('keydown', onKey)
  window.clearTimeout(hideTimer)
  if (timeUpdateFrame) cancelAnimationFrame(timeUpdateFrame)
  if (progressTimer) window.clearInterval(progressTimer)
  if (playing.value) void saveProgress(true)
  void stopSession()
})

function openWeb() {
  if (webOnly.value) openExternal(webOnly.value)
  else if (playback.value?.url) openExternal(playback.value.url)
}
</script>

<template>
  <div class="vp" :class="{ idle: controlsHidden && playing && !showEpisodes && !showLines }">
    <!-- Top bar -->
    <header class="vp-top">
      <div class="vp-top-left">
        <button class="vp-icon-btn" title="返回" @click="exitPlayer"><ArrowLeft /></button>
        <div class="vp-titles">
          <div class="vp-work ellipsis">{{ workTitle || '播放' }}</div>
          <div class="vp-chapter ellipsis">
            {{ currentLabel }}
            <span v-if="offlineMode" class="vp-offline"><WifiOff /> 离线播放</span>
          </div>
        </div>
      </div>
      <div v-if="lines && lines.options.length > 0" class="vp-top-right">
        <span v-if="chapters.length > 0" class="vp-top-count">{{ chapterIndex + 1 }} / {{ chapters.length }}</span>
        <button
          class="vp-chip vp-chip-download"
          :class="{ done: isCurrentDownloaded, queued: isCurrentQueued }"
          :disabled="downloadBusy || isCurrentDownloaded || isCurrentQueued || !lines || lines.options.length === 0"
          :title="downloadTitle"
          @click.stop="downloadCurrent"
        >
          <Loader2 v-if="downloadBusy" class="spin" />
          <Check v-else-if="isCurrentDownloaded || isCurrentQueued" />
          <Download v-else />
          {{ downloadBusy ? '加入中…' : isCurrentDownloaded ? '已下载' : isCurrentQueued ? '已加入' : '下载' }}
        </button>
        <button class="vp-chip" @click="showLines = !showLines; showSpeedMenu = false">
          <Layers /> {{ lineLabel }}
        </button>
        <button v-if="chapters.length > 0" class="vp-chip" @click="showEpisodes = !showEpisodes">
          <ListVideo /> 选集
        </button>
      </div>
    </header>

    <!-- Stage -->
    <div ref="stageEl" class="vp-stage" @mousemove="showControls" @click="onStageClick">
      <video
        v-show="playback && !webOnly"
        ref="videoEl"
        class="vp-video"
        playsinline
        preload="auto"
        @click="onVideoClick"
        @dblclick.stop="toggleFullscreen"
        @loadedmetadata="onLoadedMetadata"
        @timeupdate="onTimeUpdate"
        @progress="onTimeUpdate"
        @playing="onPlaying"
        @play="onPlaying"
        @pause="onPause"
        @ended="onEnded"
        @waiting="onWaiting"
        @canplay="onCanPlay"
        @error="onVideoError"
        @volumechange="onVideoVolumeChange"
      />

      <!-- Loading lines / initial -->
      <div v-if="loadingLines" class="vp-overlay">
        <span class="spinner spinner-lg" />
        <span>正在获取播放地址…</span>
      </div>

      <!-- Web only -->
      <div v-else-if="webOnly && !lines?.options?.length" class="vp-overlay vp-message">
        <div class="vp-msg-icon"><Layers /></div>
        <div class="vp-msg-title">该站点仅支持网页播放</div>
        <div class="vp-msg-desc">此站点没有可用的原生视频流，你可以在系统浏览器或原站页面中观看。</div>
        <div class="row gap-10 mt-12">
          <button class="btn btn-primary btn-lg" @click="openWeb">打开播放页面</button>
          <button class="btn btn-outline btn-lg vp-ghost" @click="exitPlayer">返回详情</button>
        </div>
      </div>

      <!-- Error -->
      <div v-else-if="error && !webOnly" class="vp-overlay vp-message">
        <AlertTriangle style="width: 38px; height: 38px; color: #fb7185" />
        <div class="vp-msg-title">无法播放</div>
        <div class="vp-msg-desc">{{ error }}</div>
        <div class="row gap-10 mt-12">
          <button class="btn btn-primary" @click="retry"><RotateCw /> 重试</button>
          <button v-if="lines && lines.options.length > 1" class="btn btn-outline vp-ghost" @click="showLines = true">切换线路</button>
          <button class="btn btn-outline vp-ghost" @click="exitPlayer">返回</button>
        </div>
      </div>

      <template v-else-if="playback && !webOnly">
        <!-- Buffering -->
        <div v-if="waiting && !showResumePrompt && !ended" class="vp-buffering">
          <span class="spinner spinner-lg" />
        </div>

        <!-- Resume prompt -->
        <div v-if="showResumePrompt" class="vp-resume card" @click.stop>
          <div class="vp-resume-title">上次看到 <b>{{ formatDuration(resumeAt) }}</b></div>
          <div class="vp-resume-sub">{{ currentLabel }}</div>
          <div class="row gap-10 mt-12">
            <button class="btn btn-primary" @click="resumeContinue"><Play /> 继续播放</button>
            <button class="btn btn-outline vp-ghost" @click="resumeFromStart"><RotateCcw /> 从头播放</button>
          </div>
        </div>

        <!-- Big play button when paused -->
        <button v-if="!playing && !waiting && !showResumePrompt && !ended && !error" class="vp-bigplay" @click.stop="togglePlay">
          <Play />
        </button>

        <!-- Ended overlay -->
        <div v-if="ended" class="vp-ended" @click.stop>
          <div class="vp-ended-title">已播放完毕</div>
          <div class="row gap-10 mt-12">
            <button class="btn btn-outline vp-ghost" @click="resumeFromStart"><RotateCcw /> 重新播放</button>
            <button v-if="nextChapter" class="btn btn-primary" @click="switchChapter(nextChapter)">下一集 <SkipForward /></button>
            <button v-else class="btn btn-primary" @click="exitPlayer">返回详情</button>
          </div>
        </div>
      </template>
    </div>

    <!-- Controls -->
    <footer v-if="playback && !webOnly && !error" class="vp-controls" @click.stop>
      <div class="vp-seek-row">
        <span class="vp-time">{{ formatDuration(currentTime) || '0:00' }}</span>
        <div class="vp-seek">
          <div class="vp-seek-track">
            <div class="vp-seek-buffer" :style="{ width: `${bufferPercent}%` }" />
            <div class="vp-seek-fill" :style="{ width: `${seekPercent}%` }" />
          </div>
          <input
            class="vp-seek-input"
            type="range"
            min="0"
            max="100"
            step="0.05"
            :value="seekPercent"
            :disabled="!duration"
            @input="onSeekInput"
          />
        </div>
        <span class="vp-time">{{ formatDuration(duration) || '--:--' }}</span>
      </div>

      <div class="vp-control-row">
        <button class="vp-icon-btn" :title="playing ? '暂停 (空格)' : '播放 (空格)'" @click="togglePlay">
          <Pause v-if="playing" />
          <Play v-else />
        </button>
        <button class="vp-icon-btn" :title="muted ? '取消静音 (M)' : '静音 (M)'" @click="toggleMute">
          <VolumeX v-if="muted || volume === 0" />
          <Volume2 v-else />
        </button>
        <input
          class="vp-volume"
          type="range"
          min="0"
          max="1"
          step="0.02"
          :value="muted ? 0 : volume"
          :style="{ '--pct': `${(muted ? 0 : volume) * 100}%` }"
          @input="setVolume(Number(($event.target as HTMLInputElement).value))"
        />

        <div class="vp-control-title ellipsis">{{ workTitle }}<span v-if="chapterTitle"> · {{ currentLabel }}</span></div>

        <div class="vp-control-right">
          <div class="vp-pop-wrap">
            <button class="vp-text-btn" title="播放速度" @click="showSpeedMenu = !showSpeedMenu; showLines = false">
              <Gauge /> {{ rate }}x
            </button>
            <div v-if="showSpeedMenu" class="vp-pop">
              <button v-for="speed in speeds" :key="speed" class="vp-pop-item" :class="{ active: rate === speed }" @click="setSpeed(speed)">
                <span>{{ speed }}x</span>
                <Check v-if="rate === speed" />
              </button>
            </div>
          </div>
          <div class="vp-pop-wrap">
            <button class="vp-text-btn" @click="showLines = !showLines; showSpeedMenu = false">
              <Layers /> {{ lineLabel }}
            </button>
            <div v-if="showLines && lines" class="vp-pop">
              <div class="vp-pop-title">播放线路</div>
              <button v-for="(line, index) in lines.options" :key="index" class="vp-pop-item" :class="{ active: currentLine === index }" @click="selectLine(index)">
                <span>{{ line.label }} <em v-if="line.preferred">推荐</em></span>
                <Check v-if="currentLine === index" />
              </button>
            </div>
          </div>
          <button v-if="chapters.length > 0" class="vp-icon-btn" title="选集" @click="showEpisodes = !showEpisodes">
            <ListVideo />
          </button>
          <button class="vp-icon-btn" :title="fullscreen ? '退出全屏 (F)' : '全屏 (F)'" @click="toggleFullscreen">
            <Minimize v-if="fullscreen" />
            <Maximize v-else />
          </button>
        </div>
      </div>
    </footer>

    <!-- Episode drawer -->
    <Transition name="slide">
      <aside v-if="showEpisodes" class="vp-drawer">
        <div class="vp-drawer-head">
          <div>
            <div class="vp-drawer-title">选集</div>
            <div class="faint" style="font-size: 12px">共 {{ chapters.length }} 集</div>
          </div>
          <button class="vp-icon-btn" @click="showEpisodes = false"><ArrowLeft /></button>
        </div>
        <div class="vp-episode-list">
          <button
            v-for="(item, index) in chapters"
            :key="item.id"
            class="vp-episode"
            :class="{ active: item.id === chapter }"
            @click="switchChapter(item)"
          >
            <span class="vp-episode-num">{{ index + 1 }}</span>
            <span class="vp-episode-title line-clamp-2">{{ item.title || `第 ${index + 1} 集` }}</span>
            <Play v-if="item.id === chapter" class="vp-episode-play" />
            <ChevronRight v-else class="vp-episode-arrow" />
          </button>
        </div>
      </aside>
    </Transition>
  </div>
</template>

<style scoped>
.vp {
  position: relative;
  height: 100%;
  width: 100%;
  background: #04050a;
  color: #eef0f8;
  overflow: hidden;
  user-select: none;
}
.vp.idle {
  cursor: none;
}
.vp-top {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  z-index: 20;
  height: 68px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 0 18px;
  background: linear-gradient(to bottom, rgba(4, 5, 10, 0.86), transparent);
  transition: opacity 0.3s var(--ease), transform 0.3s var(--ease);
}
.vp.idle .vp-top {
  opacity: 0;
  transform: translateY(-8px);
  pointer-events: none;
}
.vp-top-left {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  flex: 1;
}
.vp-titles {
  min-width: 0;
}
.vp-work {
  font-size: 14px;
  font-weight: 700;
  color: #fff;
  line-height: 1.3;
}
.vp-chapter {
  font-size: 12px;
  color: rgba(238, 240, 248, 0.62);
  margin-top: 2px;
  display: flex;
  align-items: center;
  gap: 8px;
}
.vp-offline {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  color: #34d399;
  font-weight: 600;
}
.vp-offline svg {
  width: 11px;
  height: 11px;
}
.vp-top-right {
  display: flex;
  align-items: center;
  gap: 8px;
}
.vp-top-count {
  font-size: 12.5px;
  font-weight: 700;
  color: rgba(238, 240, 248, 0.65);
  font-variant-numeric: tabular-nums;
  margin-right: 4px;
}
.vp-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 34px;
  padding: 0 13px;
  border-radius: 11px;
  background: rgba(255, 255, 255, 0.1);
  border: 1px solid rgba(255, 255, 255, 0.12);
  backdrop-filter: blur(14px);
  color: #fff;
  font-size: 12.5px;
  font-weight: 650;
  transition: all 0.2s;
  white-space: nowrap;
}
.vp-chip:hover {
  background: rgba(255, 255, 255, 0.18);
}
.vp-chip svg {
  width: 14px;
  height: 14px;
}
.vp-chip:disabled {
  cursor: default;
}
.vp-chip-download:not(.done):not(.queued):not(:disabled) {
  background: rgba(var(--accent-rgb), 0.3);
  border-color: rgba(var(--accent-rgb), 0.5);
}
.vp-chip-download:not(.done):not(.queued):not(:disabled):hover {
  background: rgba(var(--accent-rgb), 0.46);
}
.vp-chip-download.done {
  color: #6ee7b7;
  background: rgba(52, 211, 153, 0.16);
  border-color: rgba(52, 211, 153, 0.34);
  opacity: 0.9;
}
.vp-chip-download.queued {
  color: #93c5fd;
  background: rgba(96, 165, 250, 0.16);
  border-color: rgba(96, 165, 250, 0.34);
  opacity: 0.9;
}
.spin {
  animation: spin 0.8s linear infinite;
}
.vp-icon-btn {
  width: 38px;
  height: 38px;
  border-radius: 11px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: rgba(238, 240, 248, 0.86);
  transition: all 0.2s;
  flex-shrink: 0;
}
.vp-icon-btn:hover {
  background: rgba(255, 255, 255, 0.12);
  color: #fff;
}
.vp-icon-btn svg {
  width: 19px;
  height: 19px;
}

.vp-stage {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: #04050a;
}
.vp-video {
  width: 100%;
  height: 100%;
  object-fit: contain;
  background: #000;
  outline: none;
}
.vp-overlay {
  position: absolute;
  inset: 0;
  z-index: 10;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  color: rgba(238, 240, 248, 0.66);
  font-size: 13.5px;
  background: radial-gradient(600px 400px at 50% 45%, rgba(139, 123, 255, 0.14), transparent 70%);
}
.vp-message {
  padding: 32px;
  text-align: center;
}
.vp-msg-icon {
  width: 64px;
  height: 64px;
  border-radius: 20px;
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
}
.vp-msg-icon svg {
  width: 28px;
  height: 28px;
}
.vp-msg-title {
  font-size: 20px;
  font-weight: 750;
  color: #fff;
}
.vp-msg-desc {
  max-width: 460px;
  line-height: 1.65;
  color: rgba(238, 240, 248, 0.62);
}
.vp-ghost {
  background: rgba(255, 255, 255, 0.08);
  border-color: rgba(255, 255, 255, 0.16);
  color: #fff;
}
.vp-ghost:hover {
  background: rgba(255, 255, 255, 0.16);
}
.vp-buffering {
  position: absolute;
  z-index: 12;
  display: flex;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}
.vp-buffering .spinner {
  border-color: rgba(255, 255, 255, 0.18);
  border-top-color: #fff;
}
.vp-bigplay {
  position: absolute;
  z-index: 12;
  width: 78px;
  height: 78px;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.94);
  color: #111;
  display: flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 24px 50px -16px rgba(0, 0, 0, 0.7), 0 0 0 10px rgba(255, 255, 255, 0.1);
  transition: transform 0.2s var(--ease), background 0.2s;
}
.vp-bigplay:hover {
  transform: scale(1.06);
  background: #fff;
}
.vp-bigplay svg {
  width: 30px;
  height: 30px;
  margin-left: 4px;
}
.vp-resume {
  position: relative;
  z-index: 14;
  padding: 20px 22px;
  border-radius: 20px;
  background: rgba(16, 18, 30, 0.86);
  border: 1px solid rgba(255, 255, 255, 0.14);
  backdrop-filter: blur(24px);
  box-shadow: 0 30px 70px -24px rgba(0, 0, 0, 0.9);
  color: #fff;
  min-width: 300px;
}
.vp-resume-title {
  font-size: 15px;
  font-weight: 650;
}
.vp-resume-title b {
  color: var(--accent-2);
}
.vp-resume-sub {
  font-size: 12px;
  color: rgba(238, 240, 248, 0.55);
  margin-top: 3px;
}
.vp-ended {
  position: absolute;
  z-index: 14;
  padding: 24px 26px;
  border-radius: 22px;
  background: rgba(16, 18, 30, 0.86);
  border: 1px solid rgba(255, 255, 255, 0.14);
  backdrop-filter: blur(24px);
  text-align: center;
  box-shadow: 0 30px 70px -24px rgba(0, 0, 0, 0.9);
}
.vp-ended-title {
  font-size: 16px;
  font-weight: 700;
  color: #fff;
}

.vp-controls {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 20;
  padding: 34px 20px 14px;
  background: linear-gradient(to top, rgba(4, 5, 10, 0.94) 10%, rgba(4, 5, 10, 0.55) 60%, transparent);
  transition: opacity 0.3s var(--ease), transform 0.3s var(--ease);
}
.vp.idle .vp-controls {
  opacity: 0;
  transform: translateY(8px);
  pointer-events: none;
}
.vp-seek-row {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 8px;
}
.vp-time {
  font-size: 12px;
  font-weight: 600;
  color: rgba(238, 240, 248, 0.78);
  font-variant-numeric: tabular-nums;
  min-width: 46px;
  text-align: center;
}
.vp-seek {
  position: relative;
  flex: 1;
  height: 18px;
  display: flex;
  align-items: center;
  cursor: pointer;
}
.vp-seek-track {
  position: absolute;
  left: 0;
  right: 0;
  height: 5px;
  border-radius: 99px;
  background: rgba(255, 255, 255, 0.18);
  overflow: hidden;
  transition: height 0.15s;
}
.vp-seek:hover .vp-seek-track {
  height: 7px;
}
.vp-seek-buffer {
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  background: rgba(255, 255, 255, 0.28);
}
.vp-seek-fill {
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  background: var(--accent-grad);
  border-radius: 99px;
}
.vp-seek-input {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  margin: 0;
  -webkit-appearance: none;
  appearance: none;
  background: transparent;
  opacity: 0;
  cursor: pointer;
}
.vp-seek:hover .vp-seek-input::-webkit-slider-thumb,
.vp-seek-input::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: #fff;
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.5);
}
.vp-seek-input:not(:disabled) {
  opacity: 0.001;
}
.vp-control-row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.vp-volume {
  -webkit-appearance: none;
  appearance: none;
  width: 84px;
  height: 4px;
  border-radius: 99px;
  background: linear-gradient(to right, #fff 0%, #fff var(--pct, 100%), rgba(255, 255, 255, 0.22) var(--pct, 100%));
  outline: none;
  cursor: pointer;
  margin: 0 4px 0 2px;
}
.vp-volume::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: 11px;
  height: 11px;
  border-radius: 50%;
  background: #fff;
}
.vp-control-title {
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  font-weight: 600;
  color: rgba(238, 240, 248, 0.6);
  padding: 0 8px;
}
.vp-control-right {
  display: flex;
  align-items: center;
  gap: 4px;
}
.vp-text-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 34px;
  padding: 0 11px;
  border-radius: 10px;
  font-size: 12.5px;
  font-weight: 650;
  color: rgba(238, 240, 248, 0.86);
  transition: all 0.2s;
  white-space: nowrap;
}
.vp-text-btn:hover {
  background: rgba(255, 255, 255, 0.12);
  color: #fff;
}
.vp-text-btn svg {
  width: 15px;
  height: 15px;
}
.vp-pop-wrap {
  position: relative;
}
.vp-pop {
  position: absolute;
  right: 0;
  bottom: 44px;
  min-width: 170px;
  max-height: 300px;
  overflow-y: auto;
  padding: 7px;
  border-radius: 15px;
  background: rgba(18, 20, 34, 0.96);
  border: 1px solid rgba(255, 255, 255, 0.12);
  backdrop-filter: blur(24px);
  box-shadow: 0 22px 50px -18px rgba(0, 0, 0, 0.9);
  z-index: 30;
}
.vp-pop-title {
  padding: 6px 10px 4px;
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.1em;
  color: rgba(238, 240, 248, 0.45);
}
.vp-pop-item {
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 8px 10px;
  border-radius: 10px;
  font-size: 13px;
  font-weight: 600;
  color: rgba(238, 240, 248, 0.82);
  text-align: left;
  transition: background 0.15s;
}
.vp-pop-item:hover {
  background: rgba(255, 255, 255, 0.08);
  color: #fff;
}
.vp-pop-item.active {
  background: var(--accent-soft);
  color: var(--accent-2);
}
.vp-pop-item em {
  font-style: normal;
  font-size: 10.5px;
  font-weight: 700;
  padding: 1px 6px;
  border-radius: 99px;
  background: rgba(var(--accent-rgb), 0.25);
  color: var(--accent-2);
  margin-left: 4px;
}
.vp-pop-item svg {
  width: 14px;
  height: 14px;
  flex-shrink: 0;
}
.vp-drawer {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  width: min(360px, 86vw);
  z-index: 40;
  background: rgba(12, 14, 24, 0.94);
  border-left: 1px solid rgba(255, 255, 255, 0.1);
  backdrop-filter: blur(26px);
  display: flex;
  flex-direction: column;
  box-shadow: -30px 0 60px -30px rgba(0, 0, 0, 0.8);
}
.vp-drawer-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 20px 18px 14px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
}
.vp-drawer-title {
  font-size: 16px;
  font-weight: 750;
}
.vp-episode-list {
  flex: 1;
  overflow-y: auto;
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.vp-episode {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 10px;
  border-radius: 12px;
  text-align: left;
  color: rgba(238, 240, 248, 0.82);
  transition: all 0.15s;
}
.vp-episode:hover {
  background: rgba(255, 255, 255, 0.07);
}
.vp-episode.active {
  background: var(--accent-soft);
  color: #fff;
}
.vp-episode-num {
  width: 30px;
  height: 30px;
  border-radius: 9px;
  background: rgba(255, 255, 255, 0.08);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 12px;
  font-weight: 700;
  flex-shrink: 0;
}
.vp-episode.active .vp-episode-num {
  background: var(--accent-grad);
  color: #fff;
}
.vp-episode-title {
  flex: 1;
  min-width: 0;
  font-size: 13px;
  font-weight: 600;
  line-height: 1.45;
}
.vp-episode-play {
  width: 15px;
  height: 15px;
  color: var(--accent-2);
  flex-shrink: 0;
}
.vp-episode-arrow {
  width: 15px;
  height: 15px;
  opacity: 0.35;
  flex-shrink: 0;
}
</style>
