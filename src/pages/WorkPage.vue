<script setup lang="ts">
import { computed, onActivated, onMounted, reactive, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  AlertTriangle,
  ArrowLeft,
  BookOpen,
  Check,
  CheckCircle2,
  ChevronDown,
  Clock3,
  Download,
  ExternalLink,
  Eye,
  FileText,
  FolderHeart,
  Globe2,
  Heart,
  Layers,
  Loader2,
  Play,
  RefreshCw,
  Star,
  User,
} from 'lucide-vue-next'
import {
  api,
  coverFallback,
  openExternal,
  type Chapter,
  type TagEntry,
  type TagGroup,
  type WorkDetail,
  type WorkItem,
} from '../api'
import AsyncImage from '../components/AsyncImage.vue'
import CategoryIcon from '../components/CategoryIcon.vue'
import EmptyState from '../components/EmptyState.vue'
import Modal from '../components/Modal.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import WorkCard from '../components/WorkCard.vue'
import { useAppStore } from '../store'
import {
  categoryLabel,
  formatCount,
  formatDateTime,
  formatDuration,
  hexToRgba,
  languageLabel,
  mediaKindOf,
} from '../utils'

interface ResumeInfo {
  chapterId: string | null
  chapterTitle: string | null
  page: number
  pageCount: number
  position: number | null
}

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const source = computed(() => String(route.params.source ?? ''))
const workId = computed(() => String(route.params.id ?? ''))
const site = computed(() => store.siteMap.get(source.value))
const preview = computed(() => store.previewOf(source.value, workId.value))

const detail = ref<WorkDetail | null>(null)
const loading = ref(true)
const error = ref('')
const resume = ref<ResumeInfo | null>(null)
const readIds = ref<Set<string>>(new Set())
const downloadedIds = ref<Set<string>>(new Set())
const downloadInfo = ref<Record<string, any> | null>(null)
const descExpanded = ref(false)
const blocksRef = ref<HTMLElement | null>(null)

// favorite modal
const favOpen = ref(false)
const favSaving = ref(false)
const favCategories = ref<{ id: number; name: string; count: number; selected: boolean }[]>([])
const favSelected = ref<number[]>([])
const favInitial = ref<number[]>([])

// download modal
const downloadOpen = ref(false)
const downloadBusy = ref(false)
const downloadLines = ref<{ label: string; preferred: boolean }[]>([])
const downloadLineIndex = ref(0)
const downloadChapter = ref<Chapter | null>(null)
const downloadMode = ref<'single' | 'all'>('all')

const kind = computed(() => mediaKindOf((detail.value ?? preview.value ?? { id: workId.value, title: '' }) as WorkItem, site.value?.type))
const isVoice = computed(() => kind.value === 'voice')
const isVideo = computed(() => kind.value === 'video' || kind.value === 'voice')
const isNovel = computed(() => kind.value === 'novel')
const isExternalOnly = computed(() => ['game', 'tavern'].includes(kind.value) && !isVideo.value)
const isArticle = computed(() => kind.value === 'article' || !!detail.value?.blocks?.length)
const accent = computed(() => site.value?.color || '#8b7bff')
const cover = computed(() => {
  const d = detail.value ?? preview.value
  return d ? coverFallback(d as WorkItem) : ''
})
const capabilities = computed<Record<string, any>>(() => (site.value as Record<string, any>) ?? {})
const webOnlyVideo = computed(() => isVideo.value && !site.value?.nativeVideo && !!(site.value as any)?.webVideo)
const favorited = computed(() => store.isFavorite(source.value, workId.value))

const chapters = computed<Chapter[]>(() => {
  const list = detail.value?.chapters
  if (Array.isArray(list)) return list.filter((c) => c && c.id)
  return []
})
const hasChapters = computed(() => chapters.value.length > 0)
const singleId = computed(() => detail.value?.singleChapterId || '_')

const tagGroups = computed<TagGroup[]>(() => {
  const raw = detail.value?.tags
  if (!raw) return []
  if (Array.isArray(raw) && raw.length > 0 && typeof raw[0] === 'string') {
    return [{ namespace: 'tag', label: '标签', tags: (raw as string[]).map((name) => ({ name })) }]
  }
  return (raw as TagGroup[]).filter((g) => g && Array.isArray(g.tags) && g.tags.length > 0)
})

const authors = computed<string[]>(() => {
  const raw = detail.value?.authors
  if (!Array.isArray(raw)) return []
  return raw.filter(Boolean)
})

const description = computed(() => {
  const raw = detail.value?.description ?? ''
  return raw.trim()
})
const longDescription = computed(() => description.value.length > 260)

const primaryLabel = computed(() => {
  if (isExternalOnly.value) return '前往站点'
  if (isArticle.value) return '阅读正文'
  if (isVideo.value) {
    if (webOnlyVideo.value) return '打开原站播放'
    if (resume.value?.chapterId || resume.value?.position) return '继续播放'
    return '开始播放'
  }
  if (isNovel.value) return resume.value?.chapterId ? '继续阅读' : '开始阅读'
  return resume.value?.chapterId ? '继续阅读' : '开始阅读'
})

const statusLabel = computed(() => {
  if (downloadedIds.value.has(workId.value)) return '已加入下载'
  return '下载'
})

const relatedGroups = computed(() => {
  const groups: { title: string; items: WorkItem[] }[] = []
  const d = detail.value
  if (!d) return groups
  if (d.related?.length) groups.push({ title: '相关推荐', items: d.related })
  if (d.series?.length) groups.push({ title: '系列作品', items: d.series })
  if (d.variants?.length) groups.push({ title: '其他版本', items: d.variants })
  for (const section of d.relatedSections ?? []) {
    if (section.items?.length) groups.push({ title: section.title || '关联作品', items: section.items })
  }
  return groups
})

async function loadDetail() {
  loading.value = true
  error.value = ''
  try {
    const previewArg = preview.value ? { ...preview.value, source: source.value, id: workId.value } : undefined
    let result: WorkDetail
    try {
      result = await api.browse<WorkDetail>(source.value, 'detail', previewArg ? [workId.value, previewArg] : [workId.value])
    } catch (firstError) {
      if (previewArg) {
        result = await api.browse<WorkDetail>(source.value, 'detail', [workId.value])
      } else {
        throw firstError
      }
    }
    detail.value = { ...result, id: result.id || workId.value }
    store.rememberPreview(source.value, detail.value)
    void api.saveWorkSummary(source.value, detail.value).catch(() => undefined)
    void loadProgressAndLibrary()
  } catch (e: any) {
    error.value = e?.message ?? '加载作品详情失败'
  } finally {
    loading.value = false
  }
}

async function loadProgressAndLibrary() {
  try {
    const [resumeData, readData, library] = await Promise.all([
      api.detailResume(source.value, workId.value).catch(() => null),
      api.readChapterIds(source.value, workId.value).catch(() => []),
      api.libraryList().catch(() => []),
    ])
    resume.value = resumeData
    readIds.value = new Set(readData)
    const downloadSet = new Set<string>()
    for (const item of library) {
      if (item.source === source.value && item.id === workId.value && item.downloaded) downloadSet.add(item.id)
      if (item.source === source.value && item.id === workId.value && item.favorite) store.markFavorite(source.value, workId.value, true)
    }
    downloadedIds.value = downloadSet
    if (downloadSet.has(workId.value)) {
      downloadInfo.value = await api.downloadInfo(source.value, workId.value).catch(() => null)
    } else {
      downloadInfo.value = null
    }
  } catch {
    /* non-critical */
  }
}

function chapterRoute(chapter: Chapter) {
  const params = { source: source.value, work: workId.value, chapter: chapter.id }
  const query: Record<string, string> = { ct: chapter.title || '', wt: detail.value?.title || '' }
  if (isVideo.value) {
    return { name: 'video-player', params, query }
  }
  if (isNovel.value) return { name: 'novel-reader', params, query }
  return { name: 'comic-reader', params, query }
}

function openChapter(chapter: Chapter) {
  router.push(chapterRoute(chapter))
}

function primaryAction() {
  if (!detail.value) return
  if (isExternalOnly.value) {
    if (detail.value.url) openExternal(detail.value.url)
    else router.push({ name: 'site', params: { key: source.value } })
    return
  }
  if (isArticle.value) {
    blocksRef.value?.scrollIntoView({ behavior: 'smooth', block: 'start' })
    return
  }
  if (webOnlyVideo.value && detail.value.url) {
    openExternal(detail.value.url)
    return
  }
  if (hasChapters.value) {
    const target = chapters.value.find((c) => c.id === resume.value?.chapterId) ?? chapters.value[0]
    if (target) openChapter(target)
  } else {
    openChapter({ id: singleId.value, title: detail.value.title })
  }
}

function chapterSubtitle(chapter: Chapter): string {
  if (readIds.value.has(chapter.id)) return '已读'
  const parts: string[] = []
  if (isVideo.value) {
    if (resume.value?.chapterId === chapter.id && resume.value.position) parts.push(`上次 ${formatDuration(resume.value.position)}`)
  } else {
    if (resume.value?.chapterId === chapter.id && resume.value.pageCount) parts.push(`第 ${resume.value.page + 1}/${resume.value.pageCount} 页`)
  }
  return parts.join(' · ') || (isVideo.value ? '视频' : isNovel.value ? '章节' : '章节')
}

function searchTag(group: TagGroup, tag: TagEntry) {
  const keyword = tag.keyword || tag.searchTerm || tag.name
  const filters = tag.filters ? JSON.stringify(tag.filters) : ''
  if (!site.value?.search) {
    store.toast('该站点暂不支持搜索，无法按标签筛选', 'info')
    return
  }
  router.push({ name: 'site', params: { key: source.value }, query: { keyword, ...(filters ? { filters } : {}) } })
}

async function openFavoriteModal() {
  try {
    favCategories.value = await api.libraryCategories()
  } catch {
    favCategories.value = []
  }
  // current memberships are unknown here; treat existing favorite as fully selected until edited
  favSelected.value = []
  favInitial.value = []
  favOpen.value = true
}

async function submitFavorite() {
  if (!detail.value) return
  favSaving.value = true
  try {
    const wantFavorite = !favorited.value
    const result = await api.toggleFavorite(source.value, detail.value, wantFavorite, wantFavorite && favSelected.value.length ? favSelected.value : undefined)
    store.markFavorite(source.value, workId.value, result.favorite)
    store.toast(result.favorite ? '已收藏' : '已取消收藏', 'success')
    favOpen.value = false
    void store.refreshLibrary()
  } catch (e: any) {
    store.toast(e?.message ?? '收藏失败', 'error')
  } finally {
    favSaving.value = false
  }
}

async function quickFavoriteClick() {
  if (!detail.value) return
  if (!favorited.value) {
    await openFavoriteModal()
  } else {
    await openFavoriteModal()
  }
}

function downloadMediaKind(): string {
  if (isVoice.value) return ''
  if (isVideo.value) return 'video'
  if (isNovel.value) return 'novel'
  if (isComic.value || kind.value === 'comic') return 'comic'
  return ''
}

const isComic = computed(() => ['comic', 'gallery', 'illustration', 'mixed', 'unknown'].includes(kind.value))

async function startDownload(scope: 'single' | 'all', chapter?: Chapter) {
  const media = downloadMediaKind()
  if (!media || !detail.value) {
    store.toast('该内容类型暂不支持应用内下载', 'info')
    return
  }
  downloadMode.value = scope
  downloadChapter.value = chapter ?? null
  if (media === 'video') {
    const target = chapter ?? (hasChapters.value ? (chapters.value.find((c) => c.id === resume.value?.chapterId) ?? chapters.value[0]) : { id: singleId.value, title: detail.value.title })
    if (!target) return
    downloadChapter.value = target
    downloadBusy.value = true
    try {
      const lines = await api.videoLines(source.value, workId.value, target.id)
      if (!lines.options.length) {
        store.toast(lines.web ? '该线路仅支持网页播放，无法应用内下载' : '没有可用的下载线路', 'error')
        return
      }
      downloadLines.value = lines.options
      downloadLineIndex.value = Math.max(0, lines.options.findIndex((o) => o.preferred))
      downloadOpen.value = true
    } catch (e: any) {
      store.toast(e?.message ?? '获取下载线路失败', 'error')
    } finally {
      downloadBusy.value = false
    }
    return
  }
  await confirmDownload(0)
}

async function confirmDownload(videoLineIndex: number) {
  if (!detail.value) return
  const media = downloadMediaKind()
  if (!media) return
  downloadBusy.value = true
  try {
    let targetChapters: Chapter[]
    let singleChapterId: string | null = null
    if (media === 'video') {
      const target = downloadChapter.value ?? (hasChapters.value ? chapters.value[0] : { id: singleId.value, title: detail.value.title })
      targetChapters = [target]
      if (!hasChapters.value && detail.value.singleChapterId) singleChapterId = detail.value.singleChapterId
    } else if (downloadMode.value === 'single' && downloadChapter.value) {
      targetChapters = [downloadChapter.value]
      if (!hasChapters.value && detail.value.singleChapterId) singleChapterId = detail.value.singleChapterId
    } else if (hasChapters.value) {
      targetChapters = chapters.value
    } else {
      targetChapters = [{ id: singleId.value, title: detail.value.title }]
      if (detail.value.singleChapterId) singleChapterId = detail.value.singleChapterId
    }
    await api.downloadAdd({
      source: source.value,
      work: workId.value,
      title: detail.value.title,
      media,
      domain: detail.value.category || site.value?.category || 'other',
      cover: cover.value || null,
      singleChapterId,
      chapters: targetChapters,
      videoLineIndex: media === 'video' ? videoLineIndex : null,
    })
    downloadOpen.value = false
    const set = new Set(downloadedIds.value)
    set.add(workId.value)
    downloadedIds.value = set
    store.toast('已加入下载队列', 'success')
    void loadProgressAndLibrary()
  } catch (e: any) {
    store.toast(e?.message ?? '下载任务创建失败', 'error')
  } finally {
    downloadBusy.value = false
  }
}

function retry() {
  void loadDetail()
}

onMounted(() => {
  void loadDetail()
  void store.refreshLibrary()
})

onActivated(() => {
  // The page is kept alive: refresh favorite / download state after the user
  // deleted a task or changed categories on another page.
  if (detail.value) {
    void loadProgressAndLibrary()
    void store.refreshLibrary()
  }
})

// article blocks helpers
const articleImages = computed(() => (detail.value?.blocks ?? []).filter((b) => b.type === 'image' && b.url))
</script>

<template>
  <div class="work-page">
    <!-- Loading -->
    <div v-if="loading" class="page">
      <div class="detail-skeleton">
        <div class="skeleton" style="width: 220px; aspect-ratio: 0.7; border-radius: 22px" />
        <div class="grow stack">
          <div class="skeleton" style="height: 18px; width: 160px" />
          <div class="skeleton" style="height: 36px; width: 70%" />
          <div class="skeleton" style="height: 36px; width: 45%" />
          <div class="skeleton" style="height: 16px; width: 85%" />
          <div class="skeleton" style="height: 16px; width: 60%" />
          <div class="row gap-10 mt-12">
            <div class="skeleton" style="height: 46px; width: 170px; border-radius: 14px" />
            <div class="skeleton" style="height: 46px; width: 120px; border-radius: 14px" />
            <div class="skeleton" style="height: 46px; width: 120px; border-radius: 14px" />
          </div>
        </div>
      </div>
    </div>

    <div v-else-if="error && !detail" class="page">
      <div class="error-banner">
        <AlertTriangle />
        <div class="grow">
          <div>{{ error }}</div>
          <div class="row gap-8 mt-12 wrap">
            <button class="btn btn-outline btn-sm" @click="retry"><RefreshCw /> 重试</button>
            <button class="btn btn-ghost btn-sm" @click="router.back()"><ArrowLeft /> 返回</button>
            <button class="btn btn-soft btn-sm" @click="router.push({ name: 'site', params: { key: source } })">前往 {{ site?.name || source }}</button>
          </div>
        </div>
      </div>
    </div>

    <template v-else-if="detail">
      <!-- Backdrop header -->
      <div class="detail-backdrop" :style="{ background: `linear-gradient(135deg, ${hexToRgba(accent, 0.35)}, rgba(9, 10, 17, 0) 65%)` }">
        <div class="backdrop-bg">
          <AsyncImage v-if="cover" :source="source" :url="cover" :alt="detail.title" eager />
        </div>
      </div>

      <div class="page detail-page">
        <div class="row-between mb-16">
          <button class="btn btn-ghost btn-sm" @click="router.back()"><ArrowLeft /> 返回</button>
          <div class="row gap-8">
            <span v-if="resume?.chapterId" class="badge badge-soft">
              <Clock3 style="width: 12px; height: 12px" /> 上次看到 {{ resume.chapterTitle || resume.chapterId }}
            </span>
          </div>
        </div>

        <section class="detail-hero">
          <div class="detail-poster" :style="cover ? undefined : { background: `linear-gradient(155deg, ${hexToRgba(accent, 0.6)}, ${hexToRgba(accent, 0.2)})` }">
            <AsyncImage v-if="cover" :source="source" :url="cover" :alt="detail.title" eager />
            <div v-else class="work-cover-fallback"><CategoryIcon :kind="kind" :category="detail.category || site?.category" /></div>
            <div v-if="detail.badge" class="poster-badge badge badge-accent">{{ detail.badge }}</div>
          </div>

          <div class="detail-info">
            <div class="row gap-8 wrap">
              <button v-if="site" class="source-pill" @click="router.push({ name: 'site', params: { key: source } })">
                <SiteAvatar :name="site.name" :color="site.color" size="sm" :site-key="site.key" />
                {{ site.name }}
                <ExternalLink style="width: 11px; height: 11px; opacity: 0.6" />
              </button>
              <span class="badge badge-soft">{{ categoryLabel(detail.category || site?.category) }}</span>
              <span v-if="detail.language" class="badge badge-muted">{{ languageLabel(detail.language) }}</span>
              <span v-if="detail.workCode" class="badge badge-muted">{{ detail.workCode }}</span>
              <span v-for="edition in detail.editions ?? []" :key="edition" class="badge badge-muted">{{ edition }}</span>
            </div>

            <h1 class="detail-title selectable">{{ detail.title }}</h1>
            <p v-if="detail.subtitle" class="detail-subtitle selectable">{{ detail.subtitle }}</p>

            <div class="detail-facts">
              <span v-if="detail.rating" class="fact"><Star style="fill: #fbbf24; color: #fbbf24" /> {{ detail.rating }} 评分</span>
              <span v-if="detail.pages" class="fact"><FileText /> {{ detail.pages }} 页</span>
              <span v-if="detail.views" class="fact"><Eye /> {{ formatCount(detail.views) }} 浏览</span>
              <span v-if="detail.likes" class="fact"><Heart style="color: #fb7185" /> {{ formatCount(detail.likes) }}</span>
              <span v-if="detail.duration" class="fact"><Clock3 /> {{ formatDuration(detail.duration) }}</span>
              <span v-if="detail.size" class="fact"><Layers /> {{ detail.size }}</span>
              <span v-if="detail.uploaded" class="fact"><Clock3 /> {{ formatDateTime(detail.uploaded) }}</span>
            </div>

            <div v-if="authors.length || detail.uploader" class="detail-people">
              <div v-if="authors.length" class="person-row">
                <span class="person-label"><User /> 作者</span>
                <span class="selectable">{{ authors.join(' / ') }}</span>
              </div>
              <div v-if="detail.uploader" class="person-row">
                <span class="person-label"><Globe2 /> 上传者</span>
                <span class="selectable">{{ detail.uploader }}</span>
              </div>
            </div>

            <div class="detail-actions">
              <button class="btn btn-primary btn-lg" @click="primaryAction">
                <Play v-if="isVideo && !webOnlyVideo" />
                <ExternalLink v-else-if="webOnlyVideo" />
                <BookOpen v-else />
                {{ primaryLabel }}
              </button>
              <button class="btn btn-lg" :class="favorited ? 'btn-soft' : 'btn-outline'" @click="quickFavoriteClick">
                <Heart :style="favorited ? 'fill: currentColor' : ''" />
                {{ favorited ? '已收藏' : '收藏' }}
              </button>
              <button v-if="!webOnlyVideo && !isArticle && !isExternalOnly && downloadMediaKind()" class="btn btn-outline btn-lg" :disabled="downloadBusy" @click="startDownload('all')">
                <Loader2 v-if="downloadBusy" class="spin" />
                <CheckCircle2 v-else-if="downloadedIds.has(workId)" style="color: #34d399" />
                <Download v-else />
                {{ statusLabel }}
              </button>
              <button v-if="detail.url" class="btn btn-ghost btn-lg" @click="openExternal(detail.url)">
                <ExternalLink /> 原站页面
              </button>
            </div>

            <div v-if="downloadInfo && downloadedIds.has(workId)" class="dl-inline card">
              <div class="row-between">
                <span class="row gap-8" style="font-size: 12.5px; font-weight: 600">
                  <Download style="width: 15px; height: 15px; color: var(--accent)" />
                  下载任务 · {{ downloadInfo.status === 3 ? '已完成' : downloadInfo.status === 1 ? '下载中' : downloadInfo.status === 2 ? '已暂停' : downloadInfo.status === 4 ? '失败' : '等待中' }}
                </span>
                <span class="faint" style="font-size: 12px">{{ downloadInfo.done }}/{{ downloadInfo.total }} 项</span>
              </div>
              <div class="progress mt-8"><span :style="{ width: `${downloadInfo.total ? Math.min(100, (downloadInfo.done / downloadInfo.total) * 100) : 0}%` }" /></div>
            </div>
          </div>
        </section>

        <!-- Tags -->
        <section v-if="tagGroups.length > 0" class="detail-section">
          <h2 class="section-title">标签</h2>
          <div class="tag-groups">
            <div v-for="(group, gi) in tagGroups" :key="gi" class="tag-group">
              <span class="tag-group-label">{{ group.label || group.namespace || '标签' }}</span>
              <div class="chips">
                <button v-for="(tag, ti) in group.tags.slice(0, 40)" :key="`${ti}-${tag.name}`" class="tag" :title="`按「${tag.name}」搜索`" @click="searchTag(group, tag)">
                  {{ tag.name }}
                  <span v-if="tag.count" class="tag-count">{{ tag.count }}</span>
                </button>
              </div>
            </div>
          </div>
        </section>

        <!-- Description -->
        <section v-if="description" class="detail-section">
          <h2 class="section-title">简介</h2>
          <p class="detail-desc selectable" :class="{ collapsed: longDescription && !descExpanded }">{{ description }}</p>
          <button v-if="longDescription" class="link-btn mt-8" @click="descExpanded = !descExpanded">
            {{ descExpanded ? '收起' : '展开全部' }}
          </button>
        </section>

        <!-- Article blocks -->
        <section v-if="isArticle && detail.blocks?.length" ref="blocksRef" class="detail-section article-blocks">
          <h2 class="section-title">正文</h2>
          <div class="article-body">
            <template v-for="(block, index) in detail.blocks" :key="index">
              <p v-if="block.type === 'text' && block.text" class="article-text selectable">{{ block.text }}</p>
              <div v-else-if="block.type === 'image' && block.url" class="article-image card">
                <AsyncImage :source="source" :url="block.url" fit="contain" :alt="`图片 ${index + 1}`" />
              </div>
              <div v-else-if="block.type === 'video' && block.id" class="article-video card" @click="router.push({ name: 'video-player', params: { source, work: workId, chapter: block.id! }, query: { ct: `视频 ${index + 1}`, wt: detail.title } })">
                <div v-if="block.preview" class="article-video-bg">
                  <AsyncImage :source="source" :url="block.preview" />
                </div>
                <div class="article-video-play"><Play /></div>
                <span class="article-video-label">播放视频</span>
              </div>
            </template>
          </div>
        </section>

        <!-- Chapters -->
        <section v-if="!isArticle && !isExternalOnly && (hasChapters || !isArticle)" class="detail-section">
          <div class="row-between mb-12">
            <h2 class="section-title">
              {{ hasChapters ? `章节 · 共 ${chapters.length} ${isVideo ? '集' : '话'}` : isVideo ? '播放' : '阅读' }}
            </h2>
            <div class="row gap-8">
              <button v-if="!webOnlyVideo && hasChapters && downloadMediaKind()" class="btn btn-ghost btn-sm" :disabled="downloadBusy" @click="startDownload('all')">
                <Download /> 下载全部
              </button>
            </div>
          </div>

          <div v-if="hasChapters" class="chapter-grid">
            <button
              v-for="(chapter, index) in chapters"
              :key="chapter.id"
              class="chapter-card card card-hover"
              :class="{ current: resume?.chapterId === chapter.id }"
              @click="openChapter(chapter)"
            >
              <span class="chapter-num">{{ index + 1 }}</span>
              <div class="chapter-text">
                <div class="chapter-title line-clamp-1">{{ chapter.title || `第 ${index + 1} 话` }}</div>
                <div class="chapter-sub">
                  <span>{{ chapterSubtitle(chapter) }}</span>
                  <span v-if="readIds.has(chapter.id)" class="read-mark"><Check /> 已读</span>
                </div>
              </div>
              <span
                v-if="downloadMediaKind() && chapter.id"
                class="chapter-dl btn-icon"
                title="下载本话"
                @click.stop="startDownload('single', chapter)"
              >
                <Download />
              </span>
              <Play v-if="isVideo" class="chapter-play" />
            </button>
          </div>

          <div v-else class="single-chapter card">
            <div class="sc-icon"><component :is="isVideo ? Play : BookOpen" /></div>
            <div class="grow">
              <div class="sc-title">{{ isVideo ? '单集视频' : isNovel ? '单篇作品' : '单章作品' }}</div>
              <div class="faint" style="font-size: 12.5px; margin-top: 2px">点击右侧按钮直接{{ isVideo ? '播放' : '开始阅读' }}</div>
            </div>
            <button v-if="!webOnlyVideo && downloadMediaKind()" class="btn btn-outline" :disabled="downloadBusy" @click="startDownload('single')">
              <Download /> 下载
            </button>
            <button class="btn btn-primary" @click="primaryAction">
              <Play v-if="isVideo" /><BookOpen v-else /> {{ primaryLabel }}
            </button>
          </div>
        </section>

        <!-- Related -->
        <section v-for="(group, gi) in relatedGroups" :key="gi" class="detail-section">
          <h2 class="section-title mb-12">{{ group.title }}</h2>
          <div class="h-scroll">
            <WorkCard v-for="work in group.items" :key="`${source}:${work.id}`" :work="work" :source="source" />
          </div>
        </section>
      </div>
    </template>

    <!-- Favorite modal -->
    <Modal v-model="favOpen" :title="favorited ? '管理收藏' : '收藏到收藏夹'" :subtitle="detail?.title" width="440px">
      <div v-if="favorited" class="info-banner">
        <Heart style="fill: currentColor" /> 这篇作品已在你的收藏中。
      </div>
      <template v-if="!favorited">
        <div v-if="favCategories.length > 0" class="stack">
          <div class="field-label">选择收藏夹（可选）</div>
          <div class="fav-cats">
            <button
              v-for="cat in favCategories"
              :key="cat.id"
              class="fav-cat"
              :class="{ on: favSelected.includes(cat.id) }"
              @click="favSelected.includes(cat.id) ? (favSelected = favSelected.filter((id) => id !== cat.id)) : (favSelected = [...favSelected, cat.id])"
            >
              <span class="ss-check" :class="{ on: favSelected.includes(cat.id) }"><Check v-if="favSelected.includes(cat.id)" /></span>
              <FolderHeart />
              <span class="ellipsis">{{ cat.name }}</span>
              <span class="faint" style="font-size: 11px">{{ cat.count }}</span>
            </button>
          </div>
          <p class="field-hint">不选择收藏夹时会直接加入「未分类」。</p>
        </div>
        <p v-else class="muted" style="font-size: 13px">收藏后会保存在本地书库，可在「收藏」页整理收藏夹。</p>
      </template>
      <template #footer>
        <button class="btn btn-ghost" @click="favOpen = false">取消</button>
        <button v-if="favorited" class="btn btn-danger" :disabled="favSaving" @click="submitFavorite">
          <Loader2 v-if="favSaving" class="spin" /> 取消收藏
        </button>
        <button v-else class="btn btn-primary" :disabled="favSaving" @click="submitFavorite">
          <Loader2 v-if="favSaving" class="spin" />
          <Heart v-else /> 确认收藏
        </button>
      </template>
    </Modal>

    <!-- Download modal (video lines) -->
    <Modal v-model="downloadOpen" title="选择下载线路" :subtitle="downloadChapter?.title || detail?.title" width="440px">
      <div class="stack">
        <button
          v-for="(line, index) in downloadLines"
          :key="index"
          class="line-option card"
          :class="{ active: downloadLineIndex === index }"
          @click="downloadLineIndex = index"
        >
          <span class="radio" :class="{ on: downloadLineIndex === index }" />
          <span class="grow">
            <b>{{ line.label }}</b>
            <span v-if="line.preferred" class="badge badge-soft" style="margin-left: 8px">推荐</span>
          </span>
        </button>
      </div>
      <template #footer>
        <button class="btn btn-ghost" @click="downloadOpen = false">取消</button>
        <button class="btn btn-primary" :disabled="downloadBusy" @click="confirmDownload(downloadLineIndex)">
          <Loader2 v-if="downloadBusy" class="spin" />
          <Download v-else /> 开始下载
        </button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.work-page {
  position: relative;
  min-height: 100%;
}
.detail-backdrop {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: 420px;
  overflow: hidden;
  z-index: 0;
}
.backdrop-bg {
  position: absolute;
  inset: 0;
  opacity: 0.5;
}
.backdrop-bg :deep(.async-image img) {
  width: 100%;
  height: 100%;
  object-fit: cover;
  filter: blur(50px) saturate(1.35) brightness(0.7);
  transform: scale(1.35);
}
.detail-backdrop::after {
  content: '';
  position: absolute;
  inset: 0;
  background: linear-gradient(to bottom, transparent 0%, var(--bg) 92%);
}
.detail-page {
  position: relative;
  z-index: 1;
}
.detail-skeleton {
  display: flex;
  gap: 30px;
  padding-top: 40px;
}
.detail-hero {
  display: flex;
  gap: 32px;
  align-items: flex-start;
}
.detail-poster {
  position: relative;
  width: 228px;
  flex-shrink: 0;
  aspect-ratio: 0.7;
  border-radius: 22px;
  overflow: hidden;
  background: var(--surface-2);
  box-shadow: 0 30px 60px -24px rgba(0, 0, 0, 0.85), 0 0 0 1px var(--border);
}
.poster-badge {
  position: absolute;
  top: 12px;
  left: 12px;
  height: 26px;
  font-size: 12px;
}
.detail-info {
  flex: 1;
  min-width: 0;
  padding-top: 4px;
}
.source-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 10px 0 4px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--border);
  font-size: 12px;
  font-weight: 650;
  color: var(--text);
  transition: all 0.2s;
}
.source-pill:hover {
  border-color: rgba(var(--accent-rgb), 0.45);
  background: var(--surface-solid);
}
.source-pill .site-avatar {
  box-shadow: none;
}
.detail-title {
  margin-top: 14px;
  font-size: clamp(24px, 2.6vw, 36px);
  font-weight: 800;
  line-height: 1.2;
  letter-spacing: -0.035em;
}
.detail-subtitle {
  margin-top: 8px;
  font-size: 14px;
  color: var(--text-2);
  line-height: 1.65;
}
.detail-facts {
  display: flex;
  align-items: center;
  gap: 8px 16px;
  flex-wrap: wrap;
  margin-top: 14px;
  font-size: 12.5px;
  color: var(--text-2);
}
.fact {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}
.fact svg {
  width: 14px;
  height: 14px;
  color: var(--text-3);
}
.detail-people {
  margin-top: 14px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.person-row {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 13px;
  color: var(--text);
}
.person-label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  width: 70px;
  flex-shrink: 0;
  color: var(--text-3);
  font-size: 12px;
  font-weight: 600;
}
.person-label svg {
  width: 13px;
  height: 13px;
}
.detail-actions {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  margin-top: 22px;
}
.dl-inline {
  margin-top: 16px;
  padding: 12px 14px;
  border-radius: 14px;
  max-width: 420px;
}
.detail-section {
  margin-top: 34px;
}
.tag-groups {
  display: flex;
  flex-direction: column;
  gap: 10px;
  margin-top: 12px;
}
.tag-group {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}
.tag-group-label {
  width: 64px;
  flex-shrink: 0;
  padding-top: 5px;
  font-size: 12px;
  font-weight: 650;
  color: var(--text-3);
}
.tag-count {
  font-size: 10.5px;
  color: var(--text-3);
  font-weight: 500;
}
.detail-desc {
  margin-top: 10px;
  max-width: 900px;
  font-size: 13.5px;
  line-height: 1.8;
  color: var(--text-2);
  white-space: pre-line;
}
.detail-desc.collapsed {
  display: -webkit-box;
  -webkit-line-clamp: 4;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.article-body {
  margin-top: 14px;
  max-width: 860px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.article-text {
  font-size: 15px;
  line-height: 1.95;
  color: var(--text);
  white-space: pre-wrap;
  word-break: break-word;
}
.article-image {
  padding: 8px;
  border-radius: 18px;
  overflow: hidden;
}
.article-image :deep(.async-image) {
  aspect-ratio: auto;
  min-height: 160px;
  border-radius: 12px;
  overflow: hidden;
}
.article-image :deep(.async-image img) {
  width: 100%;
  height: auto;
  max-height: 760px;
  object-fit: contain;
  position: relative;
}
.article-video {
  position: relative;
  height: 220px;
  border-radius: 18px;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  cursor: pointer;
  background: linear-gradient(135deg, rgba(139, 123, 255, 0.25), rgba(var(--accent-rgb), 0.18));
  color: #fff;
}
.article-video-bg {
  position: absolute;
  inset: 0;
  opacity: 0.55;
}
.article-video-play {
  position: relative;
  width: 58px;
  height: 58px;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.92);
  color: #111;
  display: flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 14px 30px -10px rgba(0, 0, 0, 0.5);
}
.article-video-play svg {
  width: 24px;
  height: 24px;
  margin-left: 3px;
}
.article-video-label {
  position: relative;
  font-size: 13px;
  font-weight: 700;
  text-shadow: 0 2px 10px rgba(0, 0, 0, 0.5);
}
.chapter-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 10px;
  margin-top: 12px;
}
.chapter-card {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 12px 12px 14px;
  border-radius: 15px;
  text-align: left;
  cursor: pointer;
  min-width: 0;
}
.chapter-card.current {
  border-color: rgba(var(--accent-rgb), 0.45);
  background: linear-gradient(110deg, var(--accent-soft), var(--surface));
}
.chapter-num {
  width: 34px;
  height: 34px;
  border-radius: 11px;
  background: var(--hover);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 12.5px;
  font-weight: 700;
  color: var(--text-2);
  flex-shrink: 0;
}
.chapter-card.current .chapter-num {
  background: var(--accent-grad);
  color: #fff;
}
.chapter-text {
  flex: 1;
  min-width: 0;
}
.chapter-title {
  font-size: 13px;
  font-weight: 650;
  color: var(--text);
}
.chapter-sub {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 3px;
  font-size: 11.5px;
  color: var(--text-3);
}
.read-mark {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  color: #34d399;
  font-weight: 600;
}
.read-mark svg {
  width: 11px;
  height: 11px;
}
.chapter-dl {
  width: 32px;
  height: 32px;
  border-radius: 9px;
  flex-shrink: 0;
}
.chapter-dl svg {
  width: 15px;
  height: 15px;
}
.chapter-play {
  width: 16px;
  height: 16px;
  color: var(--text-3);
  flex-shrink: 0;
}
.single-chapter {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 16px 18px;
  border-radius: 18px;
  flex-wrap: wrap;
}
.sc-icon {
  width: 42px;
  height: 42px;
  border-radius: 13px;
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.sc-icon svg {
  width: 19px;
  height: 19px;
}
.sc-title {
  font-size: 14px;
  font-weight: 700;
}
.fav-cats {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 260px;
  overflow-y: auto;
}
.fav-cat {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 11px;
  border-radius: 12px;
  background: var(--hover);
  text-align: left;
  font-size: 13px;
  font-weight: 600;
  transition: all 0.18s;
}
.fav-cat:hover {
  background: var(--surface-3);
}
.fav-cat.on {
  background: var(--accent-soft);
  color: var(--accent);
}
.fav-cat svg {
  width: 15px;
  height: 15px;
  flex-shrink: 0;
}
.ss-check {
  width: 19px;
  height: 19px;
  border-radius: 6px;
  border: 1.5px solid var(--border-strong);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  color: #fff;
  transition: all 0.2s;
}
.ss-check svg {
  width: 12px;
  height: 12px;
}
.ss-check.on {
  background: var(--accent-grad);
  border-color: transparent;
}
.line-option {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 13px 14px;
  border-radius: 14px;
  text-align: left;
  cursor: pointer;
}
.line-option.active {
  border-color: rgba(var(--accent-rgb), 0.55);
  box-shadow: 0 0 0 3px var(--accent-ring);
}
.radio {
  width: 18px;
  height: 18px;
  border-radius: 50%;
  border: 2px solid var(--border-strong);
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}
.radio.on {
  border-color: var(--accent);
}
.radio.on::after {
  content: '';
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--accent);
}
.spin {
  animation: spin 0.8s linear infinite;
}
@media (max-width: 900px) {
  .detail-hero {
    flex-direction: column;
  }
  .detail-poster {
    width: 170px;
  }
}
</style>
