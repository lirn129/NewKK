<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  ChevronsLeft,
  ChevronsRight,
  Clock3,
  Compass,
  Download,
  Heart,
  PanelLeft,
  Rss,
  Search,
  Settings,
  SlidersHorizontal,
  Trophy,
} from 'lucide-vue-next'
import { useAppStore } from '../store'

const store = useAppStore()
const route = useRoute()
const router = useRouter()

const collapsed = computed(() => store.settings.sidebarCollapsed === true)

const groups = computed(() => [
  {
    label: '探索',
    items: [
      { name: 'discover', label: store.tr('发现'), icon: Compass, path: '/' },
      { name: 'search', label: store.tr('搜索'), icon: Search, path: '/search' },
      { name: 'rankings', label: store.tr('排行榜'), icon: Trophy, path: '/rankings' },
      { name: 'subscriptions', label: store.tr('订阅'), icon: Rss, path: '/subscriptions' },
    ],
  },
  {
    label: '书库',
    items: [
      { name: 'library', label: store.tr('收藏'), icon: Heart, path: '/library' },
      { name: 'history', label: store.tr('历史'), icon: Clock3, path: '/history' },
      { name: 'downloads', label: store.tr('下载'), icon: Download, path: '/downloads' },
    ],
  },
  {
    label: '系统',
    items: [
      { name: 'sites', label: store.tr('站点'), icon: SlidersHorizontal, path: '/sites' },
      { name: 'settings', label: store.tr('设置'), icon: Settings, path: '/settings' },
    ],
  },
])

function isActive(name: string) {
  return route.name === name || (name === 'discover' && route.name === 'site')
}

function go(path: string) {
  router.push(path)
}

function toggle() {
  void store.updateSettings({ sidebarCollapsed: !collapsed.value })
}
</script>

<template>
  <aside class="sidebar" :class="{ collapsed }">
    <div class="brand" @click="go('/')">
      <img src="/icon.png" alt="NewKK" class="brand-mark" />
      <div v-if="!collapsed" class="brand-text">
        <div class="brand-name">New<span>KK</span></div>
        <div class="brand-tag">VUE DESKTOP</div>
      </div>
    </div>

    <nav class="nav">
      <div v-for="group in groups" :key="group.label" class="nav-group">
        <div v-if="!collapsed" class="nav-label">{{ group.label }}</div>
        <div v-else class="nav-divider" />
        <button
          v-for="item in group.items"
          :key="item.name"
          class="nav-item"
          :class="{ active: isActive(item.name) }"
          :title="collapsed ? item.label : undefined"
          @click="go(item.path)"
        >
          <component :is="item.icon" class="nav-icon" />
          <span v-if="!collapsed" class="nav-text">{{ item.label }}</span>
          <span v-if="!collapsed && isActive(item.name)" class="nav-dot" />
        </button>
      </div>
    </nav>

    <div class="sidebar-foot">
      <div v-if="!collapsed" class="adult-card">
        <div class="adult-badge">18+</div>
        <div class="adult-text">
          <div class="t">仅限成年人使用</div>
          <div class="s">内容来自第三方站点</div>
        </div>
      </div>
      <div class="row-between foot-row">
        <div v-if="!collapsed" class="row gap-6 faint" style="font-size: 11.5px">
          <span class="dot-live" />
          <span>Core {{ store.boot?.coreVersion ?? '0.17.6' }}</span>
        </div>
        <button class="btn-icon collapse-btn" :title="collapsed ? '展开侧栏' : '收起侧栏'" @click="toggle">
          <ChevronsRight v-if="collapsed" />
          <ChevronsLeft v-else />
        </button>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.sidebar {
  width: var(--sidebar-w);
  flex-shrink: 0;
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 18px 14px 14px;
  background: var(--glass);
  border-right: 1px solid var(--border);
  backdrop-filter: blur(28px) saturate(1.4);
  transition: width 0.3s var(--ease);
  position: relative;
  z-index: 20;
}
.sidebar.collapsed {
  width: var(--sidebar-w-collapsed);
  padding-left: 12px;
  padding-right: 12px;
}
.brand {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 4px 6px 18px;
  cursor: pointer;
  min-height: 62px;
}
.sidebar.collapsed .brand {
  justify-content: center;
  padding-left: 0;
  padding-right: 0;
}
.brand-mark {
  width: 40px;
  height: 40px;
  border-radius: 13px;
  box-shadow: 0 10px 22px -10px var(--accent-glow), 0 0 0 1px var(--border);
  flex-shrink: 0;
  object-fit: cover;
}
.brand-name {
  font-size: 18px;
  font-weight: 800;
  letter-spacing: -0.035em;
  line-height: 1.1;
  white-space: nowrap;
}
.brand-name span {
  background: var(--accent-grad);
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
}
.brand-tag {
  font-size: 9px;
  font-weight: 700;
  letter-spacing: 0.22em;
  color: var(--text-3);
  margin-top: 4px;
}
.nav {
  flex: 1;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 2px 0;
  margin: 0 -4px;
  padding-left: 4px;
  padding-right: 4px;
}
.nav-group {
  margin-bottom: 14px;
}
.nav-label {
  padding: 8px 12px 6px;
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 0.14em;
  color: var(--text-3);
  text-transform: uppercase;
}
.nav-divider {
  height: 1px;
  background: var(--border);
  margin: 8px 10px 10px;
}
.nav-item {
  position: relative;
  width: 100%;
  height: 42px;
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 0 12px;
  border-radius: 12px;
  color: var(--text-2);
  font-size: 13.5px;
  font-weight: 600;
  transition: all 0.2s var(--ease);
  margin-bottom: 3px;
  white-space: nowrap;
}
.sidebar.collapsed .nav-item {
  justify-content: center;
  padding: 0;
}
.nav-item:hover {
  background: var(--hover);
  color: var(--text);
}
.nav-item.active {
  background: linear-gradient(100deg, rgba(var(--accent-rgb), 0.2), rgba(var(--accent-rgb), 0.05));
  color: var(--text);
}
.nav-item.active::before {
  content: '';
  position: absolute;
  left: 0;
  top: 11px;
  bottom: 11px;
  width: 3px;
  border-radius: 99px;
  background: var(--accent-grad);
  box-shadow: 0 0 12px var(--accent-glow);
}
.nav-item.active .nav-icon {
  color: var(--accent);
}
.nav-icon {
  width: 18px;
  height: 18px;
  flex-shrink: 0;
  transition: color 0.2s;
}
.nav-text {
  flex: 1;
  text-align: left;
}
.nav-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--accent);
}
.sidebar-foot {
  padding-top: 10px;
}
.adult-card {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 11px 12px;
  border-radius: 14px;
  background: linear-gradient(135deg, rgba(var(--accent-rgb), 0.16), rgba(var(--accent-rgb), 0.04));
  border: 1px solid rgba(var(--accent-rgb), 0.18);
  margin-bottom: 10px;
}
.adult-badge {
  width: 34px;
  height: 34px;
  border-radius: 10px;
  background: var(--accent-grad);
  color: #fff;
  font-weight: 800;
  font-size: 13px;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  box-shadow: 0 6px 14px -6px var(--accent-glow);
}
.adult-text .t {
  font-size: 12.5px;
  font-weight: 700;
  line-height: 1.3;
}
.adult-text .s {
  font-size: 11px;
  color: var(--text-3);
  margin-top: 2px;
}
.foot-row {
  padding: 0 4px;
}
.sidebar.collapsed .foot-row {
  justify-content: center;
}
.collapse-btn {
  width: 34px;
  height: 34px;
}
</style>
