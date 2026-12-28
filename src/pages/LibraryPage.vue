<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import {
  ArrowDown,
  ArrowUp,
  Check,
  Edit3,
  FolderHeart,
  FolderPlus,
  Heart,
  LayoutGrid,
  List,
  Loader2,
  Pencil,
  Play,
  Plus,
  Search,
  Trash2,
  X,
} from 'lucide-vue-next'
import { api, coverFallback, type CategoryRow, type SavedWork, type WorkItem } from '../api'
import AsyncImage from '../components/AsyncImage.vue'
import CategoryIcon from '../components/CategoryIcon.vue'
import EmptyState from '../components/EmptyState.vue'
import Modal from '../components/Modal.vue'
import SiteAvatar from '../components/SiteAvatar.vue'
import WorkCard from '../components/WorkCard.vue'
import { useAppStore } from '../store'
import { formatDateTime, hexToRgba } from '../utils'

const store = useAppStore()
const router = useRouter()

const list = ref<SavedWork[]>([])
const categories = ref<CategoryRow[]>([])
const loading = ref(true)
const activeCategory = ref<'all' | 'uncategorized' | number>('all')
const query = ref('')
const sortMode = ref<'recent' | 'title' | 'site'>('recent')
const view = ref<'grid' | 'list'>('grid')
const busy = ref(false)

// manage categories modal
const catModal = ref(false)
const catDraft = ref<{ id: number | null; name: string }[]>([])
const newCatName = ref('')
// edit item categories
const editItem = ref<SavedWork | null>(null)
const editSelected = ref<number[]>([])
const editOpen = ref(false)

const favorites = computed(() => list.value.filter((item) => item.favorite))

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  let rows = favorites.value.filter((item) => {
    if (activeCategory.value === 'uncategorized') return item.categoryNames.length === 0
    if (typeof activeCategory.value === 'number') {
      const cat = categories.value.find((c) => c.id === activeCategory.value)
      return cat ? item.categoryNames.includes(cat.name) : true
    }
    return true
  })
  if (q) {
    rows = rows.filter((item) => {
      const text = `${item.title} ${item.summary?.authors?.join(' ') ?? ''} ${item.categoryNames.join(' ')}`.toLowerCase()
      return text.includes(q)
    })
  }
  const sorted = [...rows]
  if (sortMode.value === 'title') sorted.sort((a, b) => a.title.localeCompare(b.title, 'zh-Hans-CN'))
  else if (sortMode.value === 'site') sorted.sort((a, b) => a.source.localeCompare(b.source) || a.title.localeCompare(b.title))
  else {
    sorted.sort((a, b) => (b.historyTimeMs ?? 0) - (a.historyTimeMs ?? 0) || a.title.localeCompare(b.title, 'zh-Hans-CN'))
  }
  return sorted
})

const uncategorizedCount = computed(() => favorites.value.filter((w) => w.categoryNames.length === 0).length)

let loadedOnce = false

// silent=true refreshes in the background without clearing the visible list
// (used when the cached page is re-activated after favoriting in a detail page).
async function load(silent = false) {
  if (!silent) loading.value = true
  try {
    const [works, cats] = await Promise.all([api.libraryList(), api.libraryCategories()])
    list.value = works
    categories.value = cats
  } catch (e: any) {
    if (!silent) store.toast(e?.message ?? '加载收藏失败', 'error')
  } finally {
    if (!silent) loading.value = false
  }
}

function workOf(item: SavedWork): WorkItem {
  const summary = item.summary ?? ({} as WorkItem)
  return {
    ...summary,
    id: item.id,
    title: item.title || summary.title || '',
    authors: summary.authors,
  } as WorkItem
}

function openWork(item: SavedWork) {
  store.rememberPreview(item.source, workOf(item))
  router.push({ name: 'work', params: { source: item.source, id: item.id } })
}

async function removeFavorite(item: SavedWork) {
  busy.value = true
  try {
    await api.toggleFavorite(item.source, workOf(item), false)
    store.markFavorite(item.source, item.id, false)
    store.toast('已取消收藏', 'success')
    await load()
    void store.refreshLibrary()
  } catch (e: any) {
    store.toast(e?.message ?? '操作失败', 'error')
  } finally {
    busy.value = false
  }
}

function openCategoryManager() {
  catDraft.value = categories.value.map((c) => ({ id: c.id, name: c.name }))
  newCatName.value = ''
  catModal.value = true
}

async function saveCategories() {
  busy.value = true
  try {
    // rename / create first
    for (const row of catDraft.value) {
      const original = categories.value.find((c) => c.id === row.id)
      const name = row.name.trim()
      if (!name) continue
      if (original && original.name !== name) await api.nameCategory(row.id, name)
    }
    // delete removed
    const keptIds = new Set(catDraft.value.map((r) => r.id).filter((id): id is number => id !== null))
    for (const original of categories.value) {
      if (!keptIds.has(original.id)) await api.removeCategory(original.id)
    }
    // create new rows, then apply the draft order to the final category ids
    for (const row of catDraft.value) {
      if (row.id === null) {
        const name = row.name.trim()
        if (name) await api.nameCategory(null, name)
      }
    }
    const refreshed = await api.libraryCategories()
    const byName = new Map(refreshed.map((c) => [c.name, c.id]))
    const finalOrder = catDraft.value
      .map((row) => row.id ?? byName.get(row.name.trim()) ?? -1)
      .filter((id) => id >= 0)
    if (finalOrder.length === refreshed.length && refreshed.length > 1) {
      try {
        await api.reorderCategories(finalOrder)
      } catch {
        /* order is best-effort; names and memberships are already saved */
      }
    }
    catModal.value = false
    store.toast('收藏夹已更新', 'success')
    await load()
    void store.refreshLibrary()
  } catch (e: any) {
    store.toast(e?.message ?? '保存失败', 'error')
  } finally {
    busy.value = false
  }
}

function addDraftCategory() {
  const name = newCatName.value.trim()
  if (!name) return
  if (catDraft.value.some((r) => r.name === name)) {
    store.toast('已存在同名收藏夹', 'info')
    return
  }
  catDraft.value.push({ id: null, name })
  newCatName.value = ''
}

function moveDraft(index: number, delta: number) {
  const target = index + delta
  if (target < 0 || target >= catDraft.value.length) return
  const rows = [...catDraft.value]
  const [row] = rows.splice(index, 1)
  rows.splice(target, 0, row!)
  catDraft.value = rows
}

function openEditCategories(item: SavedWork) {
  editItem.value = item
  editSelected.value = item.categoryNames
    .map((name) => categories.value.find((c) => c.name === name)?.id)
    .filter((id): id is number => typeof id === 'number')
  editOpen.value = true
}

async function saveEditCategories() {
  if (!editItem.value) return
  busy.value = true
  try {
    const initial = editItem.value.categoryNames
      .map((name) => categories.value.find((c) => c.name === name)?.id)
      .filter((id): id is number => typeof id === 'number')
    const added = editSelected.value.filter((id) => !initial.includes(id))
    const removed = initial.filter((id) => !editSelected.value.includes(id))
    if (added.length || removed.length) {
      await api.editFavoriteCategories(editItem.value.source, editItem.value.id, added, removed)
    }
    editOpen.value = false
    store.toast('收藏夹已更新', 'success')
    await load()
    void store.refreshLibrary()
  } catch (e: any) {
    store.toast(e?.message ?? '保存失败', 'error')
  } finally {
    busy.value = false
  }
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
  <div class="page library-page">
    <div class="page-head">
      <div>
        <h1 class="page-title">收藏</h1>
        <p class="sub">共 {{ favorites.length }} 部作品 · {{ categories.length }} 个收藏夹</p>
      </div>
      <div class="row gap-8 wrap">
        <div class="search-box" style="width: 230px">
          <Search />
          <input v-model="query" class="input" placeholder="筛选收藏…" style="height: 38px" />
        </div>
        <select v-model="sortMode" class="select" style="width: 130px; height: 38px">
          <option value="recent">最近阅读</option>
          <option value="title">按标题</option>
          <option value="site">按站点</option>
        </select>
        <div class="seg">
          <button :class="{ active: view === 'grid' }" title="网格" @click="view = 'grid'"><LayoutGrid /></button>
          <button :class="{ active: view === 'list' }" title="列表" @click="view = 'list'"><List /></button>
        </div>
        <button class="btn btn-outline" @click="openCategoryManager"><FolderPlus /> 管理收藏夹</button>
      </div>
    </div>

    <!-- Category filter -->
    <div class="lib-cats">
      <button class="lib-cat" :class="{ active: activeCategory === 'all' }" @click="activeCategory = 'all'">
        <Heart /> 全部 <span>{{ favorites.length }}</span>
      </button>
      <button class="lib-cat" :class="{ active: activeCategory === 'uncategorized' }" @click="activeCategory = 'uncategorized'">
        <FolderHeart /> 未分类 <span>{{ uncategorizedCount }}</span>
      </button>
      <button
        v-for="cat in categories"
        :key="cat.id"
        class="lib-cat"
        :class="{ active: activeCategory === cat.id }"
        @click="activeCategory = cat.id"
      >
        <FolderHeart /> {{ cat.name }} <span>{{ cat.count }}</span>
      </button>
      <button class="lib-cat add" @click="openCategoryManager"><Plus /> 新建收藏夹</button>
    </div>

    <div v-if="loading" class="work-grid mt-16" style="--card-min: 176px">
      <div v-for="n in 10" :key="n" class="sk-card">
        <div class="skeleton sk-cover" />
        <div class="skeleton sk-line" />
        <div class="skeleton sk-line short" />
      </div>
    </div>

    <div v-else-if="favorites.length === 0" class="card mt-16">
      <EmptyState :icon="Heart" title="收藏还是空的" desc="在作品详情页点击「收藏」，就能在这里整理收藏夹并随时继续阅读。">
        <button class="btn btn-primary" @click="router.push('/')">去发现作品</button>
      </EmptyState>
    </div>

    <div v-else-if="filtered.length === 0" class="card mt-16">
      <EmptyState :icon="FolderHeart" title="这里还没有作品" desc="当前筛选条件下没有收藏，试着切换收藏夹或清除筛选。">
        <button class="btn btn-outline" @click="activeCategory = 'all'; query = ''">查看全部收藏</button>
      </EmptyState>
    </div>

    <!-- Grid view -->
    <div v-else-if="view === 'grid'" class="work-grid mt-16" :style="{ '--card-min': `${Number(store.settings.gridColumns ?? 0) === 0 ? 176 : ({ 2: 300, 3: 236, 4: 192, 5: 162, 6: 138 } as Record<number, number>)[Number(store.settings.gridColumns)] ?? 176}px` }">
      <WorkCard
        v-for="(item, index) in filtered"
        :key="`${item.source}:${item.id}`"
        :work="workOf(item)"
        :source="item.source"
        show-site
        :progress="item.fraction"
        :eager="index < 6"
      />
    </div>

    <!-- List view -->
    <div v-else class="lib-list mt-16">
      <div v-for="item in filtered" :key="`${item.source}:${item.id}`" class="lib-row card card-hover" @click="openWork(item)">
        <div class="lib-cover" :style="{ background: hexToRgba(store.siteMap.get(item.source)?.color, 0.35) }">
          <AsyncImage v-if="coverFallback(workOf(item))" :source="item.source" :url="coverFallback(workOf(item))" :alt="item.title" />
          <div v-else class="work-cover-fallback"><CategoryIcon :kind="item.media" /></div>
        </div>
        <div class="lib-info">
          <div class="lib-title line-clamp-1">{{ item.title }}</div>
          <div class="lib-meta">
            <SiteAvatar :name="store.siteMap.get(item.source)?.name" :color="store.siteMap.get(item.source)?.color" size="sm" />
            <span>{{ store.siteMap.get(item.source)?.name ?? item.source }}</span>
            <span v-if="item.summary?.authors?.length">· {{ item.summary.authors.slice(0, 2).join(' / ') }}</span>
          </div>
          <div class="lib-tags">
            <span v-for="cat in item.categoryNames" :key="cat" class="badge badge-soft">{{ cat }}</span>
            <span v-if="item.categoryNames.length === 0" class="badge badge-muted">未分类</span>
            <span v-if="item.historyTimeMs" class="lib-time">上次阅读 {{ formatDateTime(item.historyTimeMs) }} · {{ item.historyChapter || `第 ${item.historyPage + 1} 页` }}</span>
          </div>
          <div v-if="item.fraction > 0" class="progress" style="margin-top: 8px; max-width: 280px"><span :style="{ width: `${Math.round(item.fraction * 100)}%` }" /></div>
        </div>
        <div class="lib-actions" @click.stop>
          <button class="btn btn-ghost btn-sm" @click="openEditCategories(item)"><FolderHeart /> 收藏夹</button>
          <button class="btn btn-soft btn-sm" @click="openWork(item)"><Play /> 打开</button>
          <button class="btn-icon" title="取消收藏" :disabled="busy" @click="removeFavorite(item)"><Trash2 /></button>
        </div>
      </div>
    </div>

    <!-- Manage categories -->
    <Modal v-model="catModal" title="管理收藏夹" subtitle="重命名、排序或删除收藏夹；删除收藏夹不会取消作品收藏。" width="480px">
      <div class="stack">
        <div v-for="(row, index) in catDraft" :key="`${row.id ?? 'new'}-${index}`" class="cat-edit-row">
          <span class="cat-edit-num">{{ index + 1 }}</span>
          <input v-model="row.name" class="input" placeholder="收藏夹名称" maxlength="40" />
          <button class="btn-icon" :disabled="index === 0" title="上移" @click="moveDraft(index, -1)"><ArrowUp /></button>
          <button class="btn-icon" :disabled="index === catDraft.length - 1" title="下移" @click="moveDraft(index, 1)"><ArrowDown /></button>
          <button class="btn-icon" title="移除" @click="catDraft.splice(index, 1)"><X /></button>
        </div>
        <div v-if="catDraft.length === 0" class="faint" style="font-size: 13px; text-align: center; padding: 14px">还没有收藏夹，在下方新建一个吧。</div>
        <div class="row gap-8">
          <input v-model="newCatName" class="input" placeholder="新收藏夹名称…" maxlength="40" @keydown.enter="addDraftCategory" />
          <button class="btn btn-outline" @click="addDraftCategory"><Plus /> 添加</button>
        </div>
      </div>
      <template #footer>
        <button class="btn btn-ghost" @click="catModal = false">取消</button>
        <button class="btn btn-primary" :disabled="busy" @click="saveCategories">
          <Loader2 v-if="busy" class="spin" /> <Check v-else /> 保存更改
        </button>
      </template>
    </Modal>

    <!-- Edit item categories -->
    <Modal v-model="editOpen" title="设置所属收藏夹" :subtitle="editItem?.title" width="420px">
      <div v-if="categories.length === 0" class="info-banner">还没有收藏夹，请先在「管理收藏夹」中创建。</div>
      <div v-else class="stack">
        <button
          v-for="cat in categories"
          :key="cat.id"
          class="edit-cat-row"
          :class="{ on: editSelected.includes(cat.id) }"
          @click="editSelected.includes(cat.id) ? (editSelected = editSelected.filter((id) => id !== cat.id)) : (editSelected = [...editSelected, cat.id])"
        >
          <span class="check-box" :class="{ on: editSelected.includes(cat.id) }"><Check v-if="editSelected.includes(cat.id)" /></span>
          <FolderHeart />
          <span class="grow">{{ cat.name }}</span>
          <span class="faint" style="font-size: 11.5px">{{ cat.count }} 部</span>
        </button>
        <p class="field-hint">不勾选任何收藏夹时，作品归入「未分类」。</p>
      </div>
      <template #footer>
        <button class="btn btn-ghost" @click="editOpen = false">取消</button>
        <button class="btn btn-primary" :disabled="busy" @click="saveEditCategories">
          <Loader2 v-if="busy" class="spin" /> 保存
        </button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.library-page {
  padding-top: 14px;
}
.lib-cats {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.lib-cat {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 34px;
  padding: 0 13px;
  border-radius: 11px;
  background: var(--surface);
  border: 1px solid var(--border);
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-2);
  transition: all 0.2s var(--ease);
  white-space: nowrap;
}
.lib-cat:hover {
  color: var(--text);
  border-color: var(--border-strong);
}
.lib-cat.active {
  background: var(--accent-grad);
  color: #fff;
  border-color: transparent;
  box-shadow: 0 8px 18px -8px var(--accent-glow);
}
.lib-cat.active span {
  background: rgba(255, 255, 255, 0.22);
  color: #fff;
}
.lib-cat svg {
  width: 14px;
  height: 14px;
}
.lib-cat span {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  height: 19px;
  padding: 0 5px;
  border-radius: 99px;
  background: var(--hover);
  font-size: 10.5px;
  font-weight: 700;
  color: var(--text-3);
}
.lib-cat.add {
  border-style: dashed;
  background: transparent;
}
.lib-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.lib-row {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 12px 14px;
  border-radius: 18px;
  cursor: pointer;
  min-width: 0;
}
.lib-cover {
  width: 62px;
  height: 84px;
  border-radius: 11px;
  overflow: hidden;
  flex-shrink: 0;
  position: relative;
}
.lib-info {
  flex: 1;
  min-width: 0;
}
.lib-title {
  font-size: 14.5px;
  font-weight: 700;
}
.lib-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-3);
  margin-top: 5px;
  flex-wrap: wrap;
}
.lib-tags {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  margin-top: 8px;
}
.lib-time {
  font-size: 11.5px;
  color: var(--text-3);
  margin-left: 4px;
}
.lib-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}
.cat-edit-row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.cat-edit-num {
  width: 22px;
  text-align: center;
  font-size: 12px;
  font-weight: 700;
  color: var(--text-3);
  flex-shrink: 0;
}
.cat-edit-row .input {
  height: 38px;
}
.cat-edit-row .btn-icon {
  width: 32px;
  height: 32px;
}
.edit-cat-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: 12px;
  background: var(--hover);
  text-align: left;
  font-size: 13px;
  font-weight: 600;
  transition: all 0.18s;
}
.edit-cat-row:hover {
  background: var(--surface-3);
}
.edit-cat-row.on {
  background: var(--accent-soft);
  color: var(--accent);
}
.edit-cat-row svg {
  width: 15px;
  height: 15px;
  flex-shrink: 0;
}
.check-box {
  width: 19px;
  height: 19px;
  border-radius: 6px;
  border: 1.5px solid var(--border-strong);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  color: #fff;
}
.check-box.on {
  background: var(--accent-grad);
  border-color: transparent;
}
.check-box svg {
  width: 12px;
  height: 12px;
}
.spin {
  animation: spin 0.8s linear infinite;
}
</style>
