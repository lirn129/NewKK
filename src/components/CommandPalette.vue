<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  Clock3,
  Compass,
  Download,
  ExternalLink,
  Heart,
  History,
  Search,
  Settings,
  SlidersHorizontal,
  Trophy,
  Rss,
} from 'lucide-vue-next'
import { api } from '../api'
import { useAppStore } from '../store'

interface PaletteItem {
  id: string
  icon: any
  title: string
  subtitle?: string
  run: () => void
}

const store = useAppStore()
const router = useRouter()
const query = ref('')
const active = ref(0)
const input = ref<HTMLInputElement | null>(null)
const refs = ref<{ source: string; id: string }[]>([])
const searching = ref(false)
let timer: number | undefined
let debounce: number | undefined

const navItems: PaletteItem[] = [
  { id: 'discover', icon: Compass, title: '前往发现页', subtitle: '浏览各站点推荐', run: () => router.push('/') },
  { id: 'search', icon: Search, title: '打开搜索', subtitle: '聚合搜索多个站点', run: () => router.push('/search') },
  { id: 'rankings', icon: Trophy, title: '排行榜', subtitle: '本子、里番与 JAV 榜单', run: () => router.push('/rankings') },
  { id: 'subscriptions', icon: Rss, title: '订阅', subtitle: '追更作者、频道与关键词', run: () => router.push('/subscriptions') },
  { id: 'library', icon: Heart, title: '我的收藏', subtitle: '收藏夹与追更', run: () => router.push('/library') },
  { id: 'history', icon: History, title: '观看历史', subtitle: '继续上次的阅读与播放', run: () => router.push('/history') },
  { id: 'downloads', icon: Download, title: '下载管理', subtitle: '离线任务与缓存', run: () => router.push('/downloads') },
  { id: 'sites', icon: SlidersHorizontal, title: '站点管理', subtitle: '启用、排序与登录站点', run: () => router.push('/sites') },
  { id: 'settings', icon: Settings, title: '设置', subtitle: '外观、阅读、隐私与备份', run: () => router.push('/settings') },
]

const items = computed<PaletteItem[]>(() => {
  const q = query.value.trim()
  if (!q) {
    return [
      ...navItems,
      ...store.searchHistory.slice(0, 6).map((term, index) => ({
        id: `history-${index}`,
        icon: Clock3,
        title: term,
        subtitle: '历史搜索',
        run: () => {
          store.addSearchHistory(term)
          router.push({ name: 'search', query: { q: term } })
        },
      })),
    ]
  }
  const list: PaletteItem[] = [
    {
      id: 'search-all',
      icon: Search,
      title: `搜索「${q}」`,
      subtitle: '在所有启用的站点中搜索',
      run: () => {
        store.addSearchHistory(q)
        router.push({ name: 'search', query: { q } })
      },
    },
  ]
  for (const term of store.searchHistory.filter((t) => t.toLowerCase().includes(q.toLowerCase())).slice(0, 4)) {
    list.push({
      id: `hist-${term}`,
      icon: Clock3,
      title: term,
      subtitle: '历史搜索',
      run: () => router.push({ name: 'search', query: { q: term } }),
    })
  }
  for (const ref of refs.value) {
    const site = store.siteMap.get(ref.source)
    list.push({
      id: `ref-${ref.source}-${ref.id}`,
      icon: ExternalLink,
      title: `在 ${site?.name ?? ref.source} 打开 ${ref.id}`,
      subtitle: '链接 / 编号直达',
      run: () => router.push({ name: 'work', params: { source: ref.source, id: ref.id } }),
    })
  }
  return list
})

watch(
  () => store.paletteOpen,
  (open) => {
    if (open) {
      query.value = ''
      refs.value = []
      active.value = 0
      void nextTick(() => input.value?.focus())
    }
  },
)

watch(query, (value) => {
  active.value = 0
  window.clearTimeout(debounce)
  const q = value.trim()
  if (!q) {
    refs.value = []
    searching.value = false
    return
  }
  searching.value = true
  debounce = window.setTimeout(async () => {
    try {
      const result = await api.searchWorkRefs(q)
      if (query.value.trim() === q) refs.value = result
    } catch {
      if (query.value.trim() === q) refs.value = []
    } finally {
      if (query.value.trim() === q) searching.value = false
    }
  }, 320)
})

function close() {
  store.paletteOpen = false
  window.clearTimeout(timer)
}

function select(item?: PaletteItem) {
  const target = item ?? items.value[active.value]
  if (!target) return
  close()
  target.run()
}

function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    close()
  } else if (event.key === 'ArrowDown') {
    event.preventDefault()
    active.value = (active.value + 1) % Math.max(1, items.value.length)
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    active.value = (active.value - 1 + items.value.length) % Math.max(1, items.value.length)
  } else if (event.key === 'Enter') {
    event.preventDefault()
    select()
  }
}
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div v-if="store.paletteOpen" class="palette-backdrop" @mousedown.self="close">
        <div class="palette" @keydown="onKey">
          <div class="palette-input">
            <Search />
            <input ref="input" v-model="query" placeholder="输入关键词搜索，或粘贴作品链接 / 编号…" spellcheck="false" />
            <span class="kbd">ESC</span>
          </div>
          <div class="palette-list">
            <button
              v-for="(item, index) in items"
              :key="item.id"
              class="palette-item"
              :class="{ active: index === active }"
              @mouseenter="active = index"
              @click="select(item)"
            >
              <span class="pi-icon"><component :is="item.icon" /></span>
              <span class="pi-text">
                <span class="pi-title ellipsis">{{ item.title }}</span>
                <span v-if="item.subtitle" class="pi-sub ellipsis">{{ item.subtitle }}</span>
              </span>
              <span v-if="index === active" class="pi-enter">↵</span>
            </button>
            <div v-if="items.length === 0" class="palette-empty">没有匹配的结果</div>
            <div v-if="searching" class="palette-hint"><span class="spinner" style="width: 13px; height: 13px" /> 正在识别链接…</div>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.palette-backdrop {
  position: fixed;
  inset: 0;
  z-index: 300;
  background: var(--overlay);
  backdrop-filter: blur(12px);
  display: flex;
  justify-content: center;
  padding: 12vh 24px 24px;
}
.palette {
  width: min(660px, 100%);
  align-self: flex-start;
  max-height: 70vh;
  display: flex;
  flex-direction: column;
  background: var(--surface-solid);
  border: 1px solid var(--border-strong);
  border-radius: 20px;
  box-shadow: var(--shadow-lg);
  overflow: hidden;
  animation: modal-in 0.28s var(--ease) both;
}
.palette-input {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 18px;
  height: 58px;
  border-bottom: 1px solid var(--border);
}
.palette-input > svg {
  width: 19px;
  height: 19px;
  color: var(--accent);
  flex-shrink: 0;
}
.palette-input input {
  flex: 1;
  height: 100%;
  background: transparent;
  border: none;
  outline: none;
  font-size: 15px;
  color: var(--text);
  user-select: text;
}
.palette-input input::placeholder {
  color: var(--text-3);
}
.palette-list {
  overflow-y: auto;
  padding: 8px;
}
.palette-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 9px 12px;
  border-radius: 12px;
  text-align: left;
  transition: background 0.15s;
}
.palette-item.active {
  background: var(--accent-soft);
}
.pi-icon {
  width: 34px;
  height: 34px;
  border-radius: 10px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--hover);
  color: var(--text-2);
  flex-shrink: 0;
}
.palette-item.active .pi-icon {
  background: var(--accent-grad);
  color: #fff;
}
.pi-icon svg {
  width: 16px;
  height: 16px;
}
.pi-text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.pi-title {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text);
}
.pi-sub {
  font-size: 11.5px;
  color: var(--text-3);
}
.pi-enter {
  font-size: 12px;
  color: var(--text-3);
  padding: 2px 7px;
  border-radius: 6px;
  background: var(--hover);
}
.palette-empty {
  padding: 28px;
  text-align: center;
  color: var(--text-3);
  font-size: 13px;
}
.palette-hint {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 14px 4px;
  font-size: 11.5px;
  color: var(--text-3);
}
</style>
