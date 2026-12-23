<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft, ArrowRight, Command, Moon, Search, Sun, X } from 'lucide-vue-next'
import { useAppStore } from '../store'

const store = useAppStore()
const route = useRoute()
const router = useRouter()
const keyword = ref('')

const isSearchPage = computed(() => route.name === 'search')
const pageTitle = computed(() => {
  const map: Record<string, string> = {
    discover: '发现',
    search: '搜索',
    site: '站点',
    work: '作品详情',
    library: '收藏',
    history: '历史',
    downloads: '下载',
    rankings: '排行榜',
    subscriptions: '订阅',
    sites: '站点管理',
    settings: '设置',
  }
  return map[String(route.name ?? '')] ?? ''
})

const currentKeyword = computed(() => (typeof route.query.q === 'string' ? route.query.q : ''))

function submit() {
  const q = keyword.value.trim()
  if (!q) return
  router.push({ name: 'search', query: { q } })
}

function back() {
  router.back()
}
function forward() {
  router.forward()
}
function toggleTheme() {
  void store.updateSettings({ theme: store.resolvedTheme === 'dark' ? 'light' : 'dark' })
}
function clearKeyword() {
  keyword.value = ''
}
</script>

<template>
  <header class="topbar">
    <div class="tb-nav">
      <button class="btn-icon" title="后退" @click="back"><ArrowLeft /></button>
      <button class="btn-icon" title="前进" @click="forward"><ArrowRight /></button>
      <div v-if="pageTitle" class="tb-title">{{ pageTitle }}</div>
    </div>

    <div class="tb-search" :class="{ focused: isSearchPage }">
      <Search />
      <input
        v-model="keyword"
        :placeholder="isSearchPage ? (currentKeyword ? `继续搜索「${currentKeyword}」…` : '搜索作品、标签、链接或番号…') : '搜索作品、标签、链接或番号…'"
        spellcheck="false"
        @keydown.enter="submit"
      />
      <button v-if="keyword" class="tb-clear" @click="clearKeyword"><X /></button>
      <button class="tb-kbd" title="打开命令面板" @click="store.paletteOpen = true">
        <Command /> K
      </button>
    </div>

    <div class="tb-actions">
      <button class="btn-icon" :title="store.resolvedTheme === 'dark' ? '切换浅色主题' : '切换深色主题'" @click="toggleTheme">
        <Sun v-if="store.resolvedTheme === 'dark'" />
        <Moon v-else />
      </button>
      <button class="btn-icon" title="设置" @click="router.push('/settings')">
        <svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
      </button>
    </div>
  </header>
</template>

<style scoped>
.topbar {
  height: var(--topbar-h);
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 18px;
  padding: 0 26px;
  position: relative;
  z-index: 15;
  background: linear-gradient(to bottom, var(--bg) 0%, transparent 100%);
}
.tb-nav {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 180px;
  flex-shrink: 0;
}
.tb-title {
  margin-left: 8px;
  font-size: 13.5px;
  font-weight: 650;
  color: var(--text-2);
  white-space: nowrap;
}
.tb-search {
  flex: 1;
  max-width: 620px;
  margin: 0 auto;
  position: relative;
  display: flex;
  align-items: center;
  height: 44px;
  border-radius: 15px;
  background: var(--surface);
  border: 1px solid var(--border);
  backdrop-filter: blur(18px);
  transition: all 0.25s var(--ease);
  box-shadow: var(--shadow-sm);
}
.tb-search:focus-within {
  border-color: rgba(var(--accent-rgb), 0.6);
  box-shadow: 0 0 0 4px var(--accent-ring), var(--shadow-sm);
  background: var(--surface-solid);
}
.tb-search > svg {
  position: absolute;
  left: 15px;
  width: 17px;
  height: 17px;
  color: var(--text-3);
  pointer-events: none;
}
.tb-search input {
  flex: 1;
  height: 100%;
  background: transparent;
  border: none;
  outline: none;
  padding: 0 112px 0 42px;
  font-size: 13.5px;
  color: var(--text);
  user-select: text;
}
.tb-search input::placeholder {
  color: var(--text-3);
}
.tb-clear {
  position: absolute;
  right: 84px;
  width: 24px;
  height: 24px;
  border-radius: 8px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-3);
}
.tb-clear:hover {
  background: var(--hover);
  color: var(--text);
}
.tb-clear svg {
  width: 14px;
  height: 14px;
}
.tb-kbd {
  position: absolute;
  right: 9px;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 26px;
  padding: 0 9px;
  border-radius: 8px;
  font-size: 11px;
  font-weight: 700;
  color: var(--text-3);
  background: var(--hover);
  border: 1px solid var(--border);
  transition: all 0.2s;
}
.tb-kbd:hover {
  color: var(--accent);
  border-color: rgba(var(--accent-rgb), 0.3);
}
.tb-kbd svg {
  width: 11px;
  height: 11px;
}
.tb-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 180px;
  justify-content: flex-end;
  flex-shrink: 0;
}
</style>
