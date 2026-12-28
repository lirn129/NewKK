<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, type RouteLocationNormalizedLoaded } from 'vue-router'
import { RefreshCw } from 'lucide-vue-next'
import CommandPalette from './components/CommandPalette.vue'
import Onboarding from './components/Onboarding.vue'
import Sidebar from './components/Sidebar.vue'
import ToastHost from './components/ToastHost.vue'
import Topbar from './components/Topbar.vue'
import { useAppStore } from './store'

const store = useAppStore()
const route = useRoute()
const content = ref<HTMLElement | null>(null)
const scrollPositions = new Map<string, number>()
let restoringScroll = false
let scrollFrame = 0

function rememberScroll(path: string, top: number) {
  scrollPositions.delete(path)
  scrollPositions.set(path, top)
  while (scrollPositions.size > 200) {
    const oldest = scrollPositions.keys().next().value
    if (oldest === undefined) break
    scrollPositions.delete(oldest)
  }
}

function onScroll() {
  if (restoringScroll || !content.value || scrollFrame) return
  scrollFrame = requestAnimationFrame(() => {
    scrollFrame = 0
    if (restoringScroll || !content.value) return
    rememberScroll(route.fullPath, content.value.scrollTop)
  })
}

function onKey(event: KeyboardEvent) {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
    event.preventDefault()
    store.paletteOpen = !store.paletteOpen
  }
}

/**
 * Stable identity for cached shell pages. List pages stay alive while a work
 * detail (or reader) is open, so returning never clears the list or refetches it.
 * Site pages include their query (feed / keyword / filters) so each browsed
 * view keeps its own state and scroll position.
 */
function viewKey(current: RouteLocationNormalizedLoaded): string {
  const epoch = store.cacheEpoch
  if (current.name === 'site') {
    const part = (value: unknown) => (typeof value === 'string' ? value : '')
    const query = [part(current.query.keyword), part(current.query.filters), part(current.query.feed)].join('\u0001')
    return `site:${String(current.params.key ?? '')}:${query}@${epoch}`
  }
  if (current.name === 'work') {
    return `work:${String(current.params.source ?? '')}:${String(current.params.id ?? '')}@${epoch}`
  }
  if (current.name === 'search') {
    const q = typeof current.query.q === 'string' ? current.query.q : ''
    return `search:${q}@${epoch}`
  }
  return `${String(current.name ?? current.path)}@${epoch}`
}

// The scroll container is shared by all shell pages, while each cached page is
// moved in and out of the document by <KeepAlive>. Capture scroll continuously
// and restore it right after the new page is patched, before the browser paints.
watch(
  () => route.fullPath,
  (next) => {
    if (route.meta.immersive) return
    const target = scrollPositions.get(next) ?? 0
    const el = content.value
    if (!el) return
    restoringScroll = true
    el.scrollTop = target
    requestAnimationFrame(() => {
      restoringScroll = false
      if (content.value && !route.meta.immersive) {
        rememberScroll(route.fullPath, content.value.scrollTop)
      }
    })
  },
  { flush: 'post' },
)

onMounted(() => {
  void store.bootstrap()
  window.addEventListener('keydown', onKey)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey)
  if (scrollFrame) cancelAnimationFrame(scrollFrame)
})
</script>

<template>
  <div class="app-root">
    <div v-if="!store.ready" class="splash">
      <div class="splash-glow" />
      <img src="/icon.png" alt="NewKK" />
      <div class="splash-title">New<span>KK</span></div>
      <div v-if="store.bootError" class="splash-error">
        <p>{{ store.bootError }}</p>
        <button class="btn btn-primary" @click="store.bootstrap()"><RefreshCw /> 重试</button>
      </div>
      <div v-else class="splash-loading">
        <span class="spinner" /> 正在加载站点插件与本地书库…
      </div>
    </div>

    <template v-else>
      <Onboarding v-if="!store.settings.adultConfirmed" />

      <!-- Shell stays mounted so cached pages survive reader/player overlays. -->
      <div class="shell">
        <Sidebar />
        <div class="main-col">
          <Topbar />
          <main ref="content" class="content scroll-page" @scroll.passive="onScroll">
            <router-view v-slot="{ Component }">
              <keep-alive :max="16">
                <component
                  :is="Component"
                  v-if="Component && !route.meta.immersive"
                  :key="viewKey(route)"
                />
              </keep-alive>
            </router-view>
          </main>
        </div>
      </div>

      <!-- Immersive readers / player are rendered above the shell as an overlay. -->
      <div v-if="route.meta.immersive" class="immersive-host">
        <router-view v-slot="{ Component }">
          <transition name="fade" mode="out-in">
            <component :is="Component" v-if="Component" :key="route.fullPath" />
          </transition>
        </router-view>
      </div>

      <CommandPalette />
      <ToastHost />
    </template>
  </div>
</template>

<style scoped>
.app-root {
  height: 100%;
  width: 100%;
}
.shell {
  display: flex;
  height: 100%;
  width: 100%;
  overflow: hidden;
}
.main-col {
  flex: 1;
  min-width: 0;
  height: 100%;
  display: flex;
  flex-direction: column;
  position: relative;
}
.content {
  flex: 1;
  min-height: 0;
  position: relative;
}
.immersive-host {
  position: fixed;
  inset: 0;
  z-index: 150;
  height: 100%;
  width: 100%;
  overflow: hidden;
  background: #05060a;
}

.splash {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 16px;
  position: relative;
  overflow: hidden;
}
.splash-glow {
  position: absolute;
  width: 620px;
  height: 620px;
  border-radius: 50%;
  background: radial-gradient(circle, rgba(var(--accent-rgb), 0.32), transparent 65%);
  filter: blur(30px);
  pointer-events: none;
}
.splash img {
  width: 86px;
  height: 86px;
  border-radius: 26px;
  box-shadow: 0 24px 50px -18px var(--accent-glow), 0 0 0 1px var(--border);
  position: relative;
  animation: splash-pop 0.6s var(--ease-spring) both;
}
.splash-title {
  font-size: 28px;
  font-weight: 800;
  letter-spacing: -0.04em;
  position: relative;
}
.splash-title span {
  background: var(--accent-grad);
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
}
.splash-loading {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--text-3);
  font-size: 13px;
  position: relative;
}
.splash-error {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 14px;
  color: #fda4af;
  max-width: 420px;
  text-align: center;
  position: relative;
}
@keyframes splash-pop {
  from {
    opacity: 0;
    transform: scale(0.8) translateY(10px);
  }
  to {
    opacity: 1;
    transform: scale(1) translateY(0);
  }
}
</style>
