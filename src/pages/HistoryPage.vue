<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Clock3, Play, Search, Trash2, X } from 'lucide-vue-next'
import { api, coverFallback, type SavedWork, type WorkItem } from '../api'
import AsyncImage from '../components/AsyncImage.vue'
import CategoryIcon from '../components/CategoryIcon.vue'
import EmptyState from '../components/EmptyState.vue'
import Modal from '../components/Modal.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import { useAppStore } from '../store'
import { formatDateTime, hexToRgba, mediaKindOf } from '../utils'

const store = useAppStore()
const router = useRouter()

const list = ref<SavedWork[]>([])
const loading = ref(true)
const query = ref('')
const busy = ref(false)
const clearOpen = ref(false)

const historyItems = computed(() =>
  list.value
    .filter((item) => item.historyMs)
    .sort((a, b) => (b.historyMs ?? 0) - (a.historyMs ?? 0)),
)

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return historyItems.value
  return historyItems.value.filter((item) => `${item.title} ${item.historyChapter ?? ''}`.toLowerCase().includes(q))
})

const grouped = computed(() => {
  const now = new Date()
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
  const groups: { label: string; items: SavedWork[] }[] = [
    { label: '今天', items: [] },
    { label: '昨天', items: [] },
    { label: '最近 7 天', items: [] },
    { label: '更早', items: [] },
  ]
  for (const item of filtered.value) {
    const time = item.historyMs ?? 0
    if (time >= startOfToday) groups[0]!.items.push(item)
    else if (time >= startOfToday - 86_400_000) groups[1]!.items.push(item)
    else if (time >= startOfToday - 7 * 86_400_000) groups[2]!.items.push(item)
    else groups[3]!.items.push(item)
  }
  return groups.filter((g) => g.items.length > 0)
})

let loadedOnce = false

async function load(silent = false) {
  if (!silent) loading.value = true
  try {
    list.value = await api.libraryList()
  } catch (e: any) {
    if (!silent) store.toast(e?.message ?? '加载历史失败', 'error')
  } finally {
    if (!silent) loading.value = false
  }
}

function workOf(item: SavedWork): WorkItem {
  return { ...(item.summary ?? {}), id: item.id, title: item.title || item.summary?.title || '' } as WorkItem
}

function openWork(item: SavedWork) {
  store.rememberPreview(item.source, workOf(item))
  router.push({ name: 'work', params: { source: item.source, id: item.id } })
}

async function removeItem(item: SavedWork) {
  try {
    await api.removeHistory([{ source: item.source, work: item.id }])
    list.value = list.value.filter((row) => !(row.source === item.source && row.id === item.id))
    void store.refreshLibrary()
  } catch (e: any) {
    store.toast(e?.message ?? '移除失败', 'error')
  }
}

async function clearAll() {
  busy.value = true
  try {
    await api.removeHistory(historyItems.value.map((item) => ({ source: item.source, work: item.id })))
    clearOpen.value = false
    store.toast('已清空历史记录', 'success')
    await load()
    void store.refreshLibrary()
  } catch (e: any) {
    store.toast(e?.message ?? '清空失败', 'error')
  } finally {
    busy.value = false
  }
}

function progressLabel(item: SavedWork): string {
  if (item.historyPageCount && item.historyPageCount > 0) {
    return `看到第 ${item.historyPage + 1} / ${item.historyPageCount} 页`
  }
  if (item.historyPosition) {
    const s = Math.floor(item.historyPosition)
    return `看到 ${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
  }
  return item.media === 'video' ? '视频' : '阅读'
}

onMounted(async () => {
  await load()
  loadedOnce = true
})

onActivated(() => {
  if (loadedOnce) void load(true)
})
</script>

<template>
  <div class="page history-page page-narrow">
    <div class="page-head">
      <div>
        <h1 class="page-title">历史</h1>
        <p class="sub">共 {{ historyItems.length }} 条阅读与播放记录</p>
      </div>
      <div class="row gap-8 wrap">
        <div class="search-box" style="width: 220px">
          <Search />
          <input v-model="query" class="input" placeholder="搜索历史…" style="height: 38px" />
        </div>
        <button class="btn btn-outline" :disabled="historyItems.length === 0" @click="clearOpen = true"><Trash2 /> 清空历史</button>
      </div>
    </div>

    <div v-if="loading" class="loading-block"><span class="spinner spinner-lg" /> 正在加载历史…</div>

    <div v-else-if="historyItems.length === 0" class="card">
      <EmptyState :icon="Clock3" title="还没有观看记录" desc="打开任意作品阅读或播放后，进度会自动保存在这里，方便随时继续。">
        <button class="btn btn-primary" @click="router.push('/')">去发现作品</button>
      </EmptyState>
    </div>

    <div v-else-if="filtered.length === 0" class="card">
      <EmptyState :icon="Search" title="没有匹配的历史记录" desc="换个关键词试试。" />
    </div>

    <template v-else>
      <section v-for="group in grouped" :key="group.label" class="history-group">
        <div class="hg-title"><Clock3 /> {{ group.label }} <span>{{ group.items.length }}</span></div>
        <div class="history-list">
          <div v-for="item in group.items" :key="`${item.source}:${item.id}`" class="history-row card card-hover" @click="openWork(item)">
            <div class="hr-cover" :style="{ background: hexToRgba(store.siteMap.get(item.source)?.color, 0.35) }">
              <AsyncImage v-if="coverFallback(workOf(item))" :source="item.source" :url="coverFallback(workOf(item))" :alt="item.title" />
              <div v-else class="work-cover-fallback"><CategoryIcon :kind="item.media || item.itemKind" :category="store.siteMap.get(item.source)?.category" /></div>
              <div v-if="item.fraction > 0" class="hr-progress"><span :style="{ width: `${Math.round(item.fraction * 100)}%` }" /></div>
            </div>
            <div class="hr-info">
              <div class="hr-title line-clamp-1">{{ item.title }}</div>
              <div class="hr-meta">
                <SiteAvatar :name="store.siteMap.get(item.source)?.name" :color="store.siteMap.get(item.source)?.color" size="sm" />
                <span>{{ store.siteMap.get(item.source)?.name ?? item.source }}</span>
                <span class="dot" />
                <span>{{ item.historyChapter || '未知章节' }}</span>
              </div>
              <div class="hr-sub">
                <span>{{ progressLabel(item) }}</span>
                <span class="dot" />
                <span>{{ formatDateTime(item.historyMs) }}</span>
                <span v-if="item.fraction > 0" class="hr-pct">{{ Math.round(item.fraction * 100) }}%</span>
              </div>
            </div>
            <div class="hr-actions" @click.stop>
              <button class="btn btn-soft btn-sm" @click="openWork(item)"><Play /> 继续</button>
              <button class="btn-icon" title="移除记录" @click="removeItem(item)"><X /></button>
            </div>
          </div>
        </div>
      </section>
    </template>

    <Modal v-model="clearOpen" title="清空全部历史？" subtitle="阅读与播放进度记录将被移除，收藏和下载不受影响。" width="420px">
      <div class="info-banner">此操作不可撤销。书籍的收藏状态与下载文件会保留，但继续阅读的进度会被清除。</div>
      <template #footer>
        <button class="btn btn-ghost" @click="clearOpen = false">取消</button>
        <button class="btn btn-danger" :disabled="busy" @click="clearAll">确认清空</button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.history-page {
  padding-top: 14px;
}
.history-group {
  margin-top: 20px;
}
.hg-title {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 13px;
  font-weight: 700;
  color: var(--text-2);
  margin-bottom: 10px;
  padding-left: 4px;
}
.hg-title svg {
  width: 15px;
  height: 15px;
  color: var(--accent);
}
.hg-title span {
  font-size: 11px;
  font-weight: 600;
  color: var(--text-3);
  background: var(--hover);
  padding: 1px 7px;
  border-radius: 99px;
}
.history-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.history-row {
  display: flex;
  align-items: center;
  gap: 15px;
  padding: 11px 14px;
  border-radius: 18px;
  cursor: pointer;
  min-width: 0;
}
.hr-cover {
  position: relative;
  width: 60px;
  height: 82px;
  border-radius: 11px;
  overflow: hidden;
  flex-shrink: 0;
}
.hr-progress {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 4px;
  background: rgba(0, 0, 0, 0.5);
}
.hr-progress > span {
  display: block;
  height: 100%;
  background: var(--accent-grad);
}
.hr-info {
  flex: 1;
  min-width: 0;
}
.hr-title {
  font-size: 14.5px;
  font-weight: 700;
}
.hr-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-2);
  margin-top: 6px;
  flex-wrap: wrap;
}
.hr-meta .dot,
.hr-sub .dot {
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: var(--text-3);
}
.hr-sub {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 11.5px;
  color: var(--text-3);
  margin-top: 5px;
  flex-wrap: wrap;
}
.hr-pct {
  color: var(--accent);
  font-weight: 700;
}
.hr-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}
</style>
