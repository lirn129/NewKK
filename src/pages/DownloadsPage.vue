<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onDeactivated, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { open } from '@tauri-apps/plugin-dialog'
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  FolderOpen,
  HardDrive,
  Loader2,
  Pause,
  Play,
  RefreshCw,
  Trash2,
  XCircle,
} from 'lucide-vue-next'
import { api, coverFallback, type SavedWork, type StorageUsage, type WorkItem } from '../api'
import AsyncImage from '../components/AsyncImage.vue'
import CategoryIcon from '../components/CategoryIcon.vue'
import EmptyState from '../components/EmptyState.vue'
import Modal from '../components/Modal.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import { useAppStore } from '../store'
import { formatBytes, formatDuration, hexToRgba } from '../utils'

interface TaskRow {
  work: SavedWork
  info: Record<string, any> | null
  busy: boolean
}

const store = useAppStore()
const router = useRouter()

const rows = ref<TaskRow[]>([])
const loading = ref(true)
const usage = ref<StorageUsage | null>(null)
const deleteTarget = ref<TaskRow | null>(null)
const deleteOpen = ref(false)
let timer: number | undefined
let disposed = false

const activeCount = computed(() => rows.value.filter((row) => isActive(row)).length)

const totalBytes = computed(() => rows.value.reduce((sum, row) => sum + Number(row.info?.bytes ?? 0), 0))

function statusOf(row: TaskRow): { label: string; kind: string; code: number } {
  const info = row.info
  const status = info?.status ?? row.work.downloadStatus ?? 0
  if (row.work.invalidDownload) return { label: '任务异常', kind: 'danger', code: -1 }
  if (info?.transferActive) return { label: '下载中', kind: 'active', code: 1 }
  if (status === 1) return { label: '下载中', kind: 'active', code: 1 }
  if (status === 3) return { label: '已完成', kind: 'done', code: 3 }
  if (status === 2) return { label: '已暂停', kind: 'paused', code: 2 }
  if (status === 4) return { label: '失败', kind: 'danger', code: 4 }
  return { label: '等待中', kind: 'queued', code: 0 }
}

function isActive(row: TaskRow) {
  const code = statusOf(row).code
  return code === 0 || code === 1
}

function workOf(row: TaskRow): WorkItem {
  return { ...(row.work.summary ?? {}), id: row.work.id, title: row.work.title || row.work.summary?.title || '' } as WorkItem
}

async function load(silent = false) {
  if (!silent) loading.value = true
  try {
    const list = await api.libraryList()
    const downloads = list.filter((w) => w.downloaded || w.invalidDownload || w.downloadStatus !== null)
    const results = await Promise.all(
      downloads.map(async (work) => {
        const existing = rows.value.find((r) => r.work.source === work.source && r.work.id === work.id)
        let info: Record<string, any> | null = null
        if (!work.invalidDownload) {
          info = await api.downloadInfo(work.source, work.id).catch(() => null)
        }
        return { work, info, busy: existing?.busy ?? false } as TaskRow
      }),
    )
    results.sort((a, b) => {
      const pa = isActive(a) ? 0 : 1
      const pb = isActive(b) ? 0 : 1
      return pa - pb
    })
    rows.value = results
  } catch (e: any) {
    if (!silent) store.toast(e?.message ?? '加载下载列表失败', 'error')
  } finally {
    loading.value = false
  }
}

async function loadUsage() {
  try {
    usage.value = await api.storageUsage()
  } catch {
    usage.value = null
  }
}

async function refreshActive() {
  // Poll only the in-flight tasks instead of reloading the whole library snapshot.
  const active = rows.value.filter((row) => isActive(row) && !row.work.invalidDownload)
  if (active.length === 0) return
  const updates = await Promise.all(
    active.map(async (row) => {
      const info = await api.downloadInfo(row.work.source, row.work.id).catch(() => null)
      return { row, info }
    }),
  )
  for (const { row, info } of updates) {
    if (info) row.info = info
  }
}

function schedule() {
  if (disposed) return
  if (timer) window.clearTimeout(timer)
  if (activeCount.value === 0) return
  timer = window.setTimeout(async () => {
    if (disposed) return
    await refreshActive()
    if (!disposed) schedule()
  }, 1500)
}

async function togglePause(row: TaskRow) {
  const code = statusOf(row).code
  row.busy = true
  try {
    if (code === 2 || code === 4) {
      await api.downloadControl(row.work.source, row.work.id, true)
      store.toast('已继续下载', 'success')
    } else {
      await api.downloadControl(row.work.source, row.work.id, false)
      store.toast('已暂停下载', 'success')
    }
    await load(true)
    schedule()
  } catch (e: any) {
    store.toast(e?.message ?? '操作失败', 'error')
  } finally {
    row.busy = false
  }
}

function askDelete(row: TaskRow) {
  deleteTarget.value = row
  deleteOpen.value = true
}

function isFinishedTask(row: TaskRow | null | undefined): boolean {
  return !!row && statusOf(row).code === 3
}

async function confirmDelete() {
  const row = deleteTarget.value
  if (!row) return
  row.busy = true
  try {
    const finished = isFinishedTask(row)
    if (row.work.invalidDownload) {
      await api.downloadDelete(row.work.source, row.work.id)
    } else {
      await api.downloadDelete(row.work.source, row.work.id)
    }
    deleteOpen.value = false
    store.toast(
      finished ? '已删除下载任务及本地文件' : '任务尚未完成，已删除该任务及已下载的文件',
      'success',
    )
    await load(true)
    void loadUsage()
    void store.refreshLibrary()
  } catch (e: any) {
    store.toast(e?.message ?? '删除失败', 'error')
  } finally {
    row.busy = false
  }
}

function openWork(row: TaskRow) {
  store.rememberPreview(row.work.source, workOf(row))
  router.push({ name: 'work', params: { source: row.work.source, id: row.work.id } })
}

async function openDir() {
  try {
    const { path } = await api.downloadDirectory()
    if (!path) return
    await api.openPath(path)
  } catch (e: any) {
    store.toast(e?.message ?? '无法打开目录', 'error')
  }
}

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

async function clearCache() {
  try {
    await api.clearCache(true)
    store.toast('已清理封面与媒体缓存', 'success')
    await loadUsage()
  } catch (e: any) {
    store.toast(e?.message ?? '清理失败', 'error')
  }
}

function percentOf(row: TaskRow): number {
  const info = row.info
  if (!info) return statusOf(row).code === 3 ? 100 : 0
  if (info.total > 0) return Math.min(100, Math.round((info.done / info.total) * 100))
  return statusOf(row).code === 3 ? 100 : 0
}

let loadedOnce = false

onMounted(async () => {
  await load()
  void loadUsage()
  schedule()
  loadedOnce = true
})

onActivated(() => {
  if (!loadedOnce) return
  void load(true).then(schedule)
  void loadUsage()
})

onDeactivated(() => {
  // KeepAlive pauses the polling timer while another page is visible.
  if (timer) {
    window.clearTimeout(timer)
    timer = undefined
  }
})

onBeforeUnmount(() => {
  disposed = true
  if (timer) window.clearTimeout(timer)
})
</script>

<template>
  <div class="page downloads-page page-narrow">
    <div class="page-head">
      <div>
        <h1 class="page-title">下载</h1>
        <p class="sub">
          共 {{ rows.length }} 个下载任务
          <template v-if="activeCount > 0"> · <span class="accent">{{ activeCount }} 个进行中</span></template>
          <template v-if="totalBytes > 0"> · 已占用 {{ formatBytes(totalBytes) }}</template>
        </p>
      </div>
      <div class="row gap-8 wrap">
        <button class="btn btn-ghost" @click="load(); loadUsage()"><RefreshCw /> 刷新</button>
        <button class="btn btn-outline" @click="chooseDownloadDir"><FolderOpen /> 更改下载目录</button>
        <button class="btn btn-ghost" @click="openDir"><FolderOpen /> 打开下载目录</button>
      </div>
    </div>

    <!-- Storage cards -->
    <div v-if="usage" class="storage-row">
      <div class="storage-card card">
        <span class="sc-label"><HardDrive /> 图片与媒体缓存</span>
        <b>{{ formatBytes(usage.homeCache + usage.mediaCache) }}</b>
        <button class="link-btn" @click="clearCache">清理缓存</button>
      </div>
      <div class="storage-card card">
        <span class="sc-label"><Download /> 离线下载</span>
        <b>{{ formatBytes(totalBytes) }}</b>
        <span class="faint" style="font-size: 11.5px">{{ rows.length }} 个任务</span>
      </div>
      <div class="storage-card card">
        <span class="sc-label"><HardDrive /> 数据库</span>
        <b>{{ formatBytes(usage.database) }}</b>
        <span class="faint" style="font-size: 11.5px">本地 SQLite 书库</span>
      </div>
      <div class="storage-card card">
        <span class="sc-label"><HardDrive /> 备份文件</span>
        <b>{{ formatBytes(usage.backups) }}</b>
        <span class="faint" style="font-size: 11.5px">位于应用数据目录</span>
      </div>
    </div>

    <div v-if="loading" class="loading-block"><span class="spinner spinner-lg" /> 正在读取下载任务…</div>

    <div v-else-if="rows.length === 0" class="card mt-16">
      <EmptyState :icon="Download" title="还没有下载任务" desc="在作品详情页点击「下载」，即可将漫画、小说或视频保存到本地离线观看。">
        <button class="btn btn-primary" @click="router.push('/')">去发现作品</button>
      </EmptyState>
    </div>

    <div v-else class="dl-list mt-16">
      <div v-for="row in rows" :key="`${row.work.source}:${row.work.id}`" class="dl-card card">
        <div class="dl-cover" :style="{ background: hexToRgba(store.siteMap.get(row.work.source)?.color, 0.35) }" @click="openWork(row)">
          <AsyncImage v-if="coverFallback(workOf(row))" :source="row.work.source" :url="coverFallback(workOf(row))" :alt="row.work.title" />
          <div v-else class="work-cover-fallback"><CategoryIcon :kind="row.work.media || row.work.itemKind" /></div>
        </div>
        <div class="dl-body">
          <div class="row-between gap-12">
            <div class="grow" style="min-width: 0">
              <div class="dl-title line-clamp-1" @click="openWork(row)">{{ row.work.title || row.work.summary?.title }}</div>
              <div class="dl-meta">
                <SiteAvatar :name="store.siteMap.get(row.work.source)?.name" :color="store.siteMap.get(row.work.source)?.color" size="sm" />
                <span>{{ store.siteMap.get(row.work.source)?.name ?? row.work.source }}</span>
                <span>·</span>
                <span>{{ row.work.media === 'video' ? '视频' : row.work.media === 'novel' ? '小说' : row.work.media === 'bundle' ? '附件' : '漫画' }}</span>
                <span>·</span>
                <span>{{ row.info?.total ?? row.work.chapters.length }} {{ row.work.media === 'video' ? '集' : '话' }}</span>
                <span v-if="row.work.categoryNames.length">· {{ row.work.categoryNames.join(' / ') }}</span>
              </div>
            </div>
            <span class="badge" :class="{
              'badge-warn': statusOf(row).kind === 'active' || statusOf(row).kind === 'queued',
              'badge-ok': statusOf(row).kind === 'done',
              'badge-muted': statusOf(row).kind === 'paused',
              'badge-danger': statusOf(row).kind === 'danger',
            }">
              <CheckCircle2 v-if="statusOf(row).kind === 'done'" style="width: 12px; height: 12px" />
              <XCircle v-else-if="statusOf(row).kind === 'danger'" style="width: 12px; height: 12px" />
              {{ statusOf(row).label }}
            </span>
          </div>

          <div class="dl-progress-row">
            <div class="progress grow">
              <span :style="{ width: `${percentOf(row)}%` }" :class="{ paused: statusOf(row).kind === 'paused', failed: statusOf(row).kind === 'danger' }" />
            </div>
            <span class="dl-pct">{{ percentOf(row) }}%</span>
          </div>

          <div class="dl-stats">
            <span v-if="row.info">{{ row.info.done ?? 0 }} / {{ row.info.total ?? 0 }} 项</span>
            <span v-if="row.info?.bytes">{{ formatBytes(row.info.bytes) }}</span>
            <span v-if="row.info?.videoQuality">{{ row.info.videoQuality }}P</span>
            <span v-if="row.info?.completed?.length" class="faint">已完成 {{ row.info.completed.length }} 项</span>
          </div>

          <div v-if="row.info?.error" class="dl-error">
            <AlertTriangle /> 下载失败：{{ row.info.error }}
          </div>

          <div class="dl-actions">
            <template v-if="statusOf(row).code === 3">
              <button class="btn btn-soft btn-sm" @click="openWork(row)"><Play /> 立即观看</button>
            </template>
            <template v-else-if="!row.work.invalidDownload">
              <button class="btn btn-outline btn-sm" :disabled="row.busy" @click="togglePause(row)">
                <Loader2 v-if="row.busy" class="spin" />
                <Play v-else-if="statusOf(row).code === 2 || statusOf(row).code === 4" />
                <Pause v-else />
                {{ statusOf(row).code === 2 || statusOf(row).code === 4 ? '继续下载' : '暂停' }}
              </button>
            </template>
            <button class="btn btn-ghost btn-sm" @click="askDelete(row)"><Trash2 /> 删除任务</button>
          </div>
        </div>
      </div>
    </div>

    <Modal v-model="deleteOpen" title="删除下载任务？" :subtitle="deleteTarget?.work.title" width="420px">
      <div class="info-banner">
        <template v-if="isFinishedTask(deleteTarget)">已下载的本地文件会一并删除；作品的收藏状态和阅读进度不受影响。</template>
        <template v-else>该任务尚未完成：确认后会立即停止下载，并删除任务记录与已下载的文件；收藏状态和阅读进度不受影响。</template>
      </div>
      <template #footer>
        <button class="btn btn-ghost" @click="deleteOpen = false">取消</button>
        <button class="btn btn-danger" :disabled="deleteTarget?.busy" @click="confirmDelete">确认删除</button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.downloads-page {
  padding-top: 14px;
}
.storage-row {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
  gap: 12px;
}
.storage-card {
  padding: 14px 16px;
  border-radius: 16px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  align-items: flex-start;
}
.sc-label {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-3);
  font-weight: 600;
}
.sc-label svg {
  width: 14px;
  height: 14px;
}
.storage-card b {
  font-size: 20px;
  font-weight: 800;
  letter-spacing: -0.02em;
}
.dl-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.dl-card {
  display: flex;
  gap: 16px;
  padding: 14px;
  border-radius: 20px;
}
.dl-cover {
  width: 78px;
  height: 106px;
  border-radius: 13px;
  overflow: hidden;
  flex-shrink: 0;
  position: relative;
  cursor: pointer;
}
.dl-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.dl-title {
  font-size: 15px;
  font-weight: 700;
  cursor: pointer;
}
.dl-title:hover {
  color: var(--accent);
}
.dl-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-3);
  margin-top: 5px;
  flex-wrap: wrap;
}
.dl-progress-row {
  display: flex;
  align-items: center;
  gap: 10px;
}
.dl-pct {
  font-size: 12px;
  font-weight: 700;
  color: var(--text-2);
  min-width: 38px;
  text-align: right;
}
.progress > span.paused {
  background: var(--text-3);
}
.progress > span.failed {
  background: linear-gradient(135deg, #f43f5e, #fb7185);
}
.dl-stats {
  display: flex;
  align-items: center;
  gap: 12px;
  font-size: 11.5px;
  color: var(--text-3);
  flex-wrap: wrap;
}
.dl-error {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: #fb7185;
}
.dl-error svg {
  width: 14px;
  height: 14px;
}
.dl-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.spin {
  animation: spin 0.8s linear infinite;
}
</style>
