import { defineStore } from 'pinia'
import { computed, reactive, ref, watch } from 'vue'
import { api, type BootstrapData, type SiteInfo, type WorkDetail, type WorkItem } from './api'
import { ensureLocale, setLocale, tr } from './i18n'
import { errorText } from './utils'

export interface ToastItem {
  id: number
  message: string
  kind: 'success' | 'error' | 'info'
}

const SEARCH_HISTORY_KEY = 'park.searchHistory'

function loadSearchHistory(): string[] {
  try {
    const raw = localStorage.getItem(SEARCH_HISTORY_KEY)
    if (!raw) return []
    const parsed = JSON.parse(raw)
    return Array.isArray(parsed) ? parsed.filter((v) => typeof v === 'string').slice(0, 16) : []
  } catch {
    return []
  }
}

export const useAppStore = defineStore('app', () => {
  const ready = ref(false)
  const bootstrapping = ref(false)
  const bootError = ref('')
  const settings = reactive<Record<string, any>>({})
  const sources = ref<SiteInfo[]>([])
  const boot = ref<BootstrapData | null>(null)
  const favoriteKeys = ref<Set<string>>(new Set())
  const libraryVersion = ref(0)
  const toasts = ref<ToastItem[]>([])
  const searchHistory = ref<string[]>(loadSearchHistory())
  const previews = new Map<string, WorkItem | WorkDetail>()
  const paletteOpen = ref(false)
  const blurredIds = ref<Set<string>>(new Set())
  const refreshTick = ref(0)
  const cacheEpoch = ref(0)
  let toastId = 0

  const enabledSites = computed(() => sources.value.filter((s) => !s.unavailable && s.enabled !== false))
  const siteMap = computed(() => {
    const map = new Map<string, SiteInfo>()
    for (const site of sources.value) map.set(site.key, site)
    return map
  })
  const languages = computed(() => boot.value?.languages ?? [])
  const domains = computed(() => boot.value?.domains ?? { order: [], dimension: {}, media: {} })
  const resolvedTheme = computed<'dark' | 'light'>(() => {
    const mode = settings.theme ?? 'dark'
    if (mode === 'system') {
      return window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark'
    }
    return mode === 'light' ? 'light' : 'dark'
  })
  const searchableSites = computed(() =>
    enabledSites.value.filter((s) => s.search && !s.reverseOnly && !s.rankingOnly && !s.metadata),
  )
  const aggregateSiteKeys = computed<string[]>(() => {
    const chosen = Array.isArray(settings.aggregateSites) ? (settings.aggregateSites as string[]) : []
    if (chosen.length > 0) return chosen
    return searchableSites.value.map((s) => s.key)
  })

  function applyAppearance() {
    const root = document.documentElement
    root.setAttribute('data-theme', resolvedTheme.value)
    root.setAttribute('data-accent', String(settings.accent ?? 'coral'))
    root.classList.toggle('blur-covers', settings.blurCovers === true)
    setLocale(String(settings.language ?? 'zh-Hans'))
  }

  watch([() => settings.theme, () => settings.accent, () => settings.blurCovers, () => settings.language], applyAppearance)

  function keyOf(source: string, id: string) {
    return `${source}:${id}`
  }

  async function bootstrap() {
    bootstrapping.value = true
    bootError.value = ''
    try {
      const data = await api.bootstrap()
      boot.value = data
      for (const key of Object.keys(settings)) delete settings[key]
      Object.assign(settings, data.settings)
      sources.value = data.sources
      cacheEpoch.value++
      applyAppearance()
      await ensureLocale(String(settings.language ?? 'zh-Hans'))
      ready.value = true
      void refreshLibrary()
    } catch (error) {
      bootError.value = errorText(error)
    } finally {
      bootstrapping.value = false
    }
  }

  async function refreshSites() {
    try {
      sources.value = await api.refreshSites()
      refreshTick.value++
    } catch (error) {
      toast(errorText(error), 'error')
    }
  }

  async function updateSettings(patch: Record<string, any>) {
    const previous: Record<string, any> = {}
    for (const key of Object.keys(patch)) previous[key] = settings[key]
    Object.assign(settings, patch)
    applyAppearance()
    try {
      const next = await api.updateSettings(patch)
      for (const key of Object.keys(settings)) delete settings[key]
      Object.assign(settings, next)
      applyAppearance()
      return next
    } catch (error) {
      Object.assign(settings, previous)
      applyAppearance()
      toast(errorText(error), 'error')
      throw error
    }
  }

  async function refreshLibrary() {
    try {
      // Only favorite membership is needed by the shell; category counts are
      // fetched by the library page itself, so avoid a full library snapshot.
      const favorites = await api.favoriteKeys()
      const keys = new Set<string>()
      for (const [source, id] of favorites) keys.add(keyOf(source, id))
      favoriteKeys.value = keys
      libraryVersion.value++
    } catch {
      /* library can be empty before first work is saved */
    }
  }

  const libraryCategories = ref<{ id: number; name: string; count: number; selected: boolean }[]>([])

  function isFavorite(source: string, id: string) {
    return favoriteKeys.value.has(keyOf(source, id))
  }

  function markFavorite(source: string, id: string, favorite: boolean) {
    const next = new Set(favoriteKeys.value)
    if (favorite) next.add(keyOf(source, id))
    else next.delete(keyOf(source, id))
    favoriteKeys.value = next
  }

  async function quickToggleFavorite(source: string, work: WorkItem) {
    const target = isFavorite(source, work.id)
    try {
      await api.toggleFavorite(source, work, !target)
      markFavorite(source, work.id, !target)
      toast(!target ? '已加入收藏' : '已取消收藏', 'success')
      void refreshLibrary()
      return !target
    } catch (error) {
      toast(errorText(error), 'error')
      return target
    }
  }

  function rememberPreview(source: string, work: WorkItem | WorkDetail) {
    const key = keyOf(source, String(work.id))
    previews.delete(key)
    previews.set(key, work)
    while (previews.size > 200) {
      const oldest = previews.keys().next().value
      if (oldest === undefined) break
      previews.delete(oldest)
    }
  }

  function previewOf(source: string, id: string) {
    return previews.get(keyOf(source, id))
  }

  function addSearchHistory(term: string) {
    const trimmed = term.trim()
    if (!trimmed) return
    searchHistory.value = [trimmed, ...searchHistory.value.filter((t) => t !== trimmed)].slice(0, 16)
    try {
      localStorage.setItem(SEARCH_HISTORY_KEY, JSON.stringify(searchHistory.value))
    } catch {
      /* ignore */
    }
  }

  function removeSearchHistory(term: string) {
    searchHistory.value = searchHistory.value.filter((t) => t !== term)
    try {
      localStorage.setItem(SEARCH_HISTORY_KEY, JSON.stringify(searchHistory.value))
    } catch {
      /* ignore */
    }
  }

  function clearSearchHistory() {
    searchHistory.value = []
    try {
      localStorage.removeItem(SEARCH_HISTORY_KEY)
    } catch {
      /* ignore */
    }
  }

  function toggleBlur(source: string, id: string) {
    const key = keyOf(source, id)
    const next = new Set(blurredIds.value)
    if (next.has(key)) next.delete(key)
    else next.add(key)
    blurredIds.value = next
  }

  function isBlurred(source: string, id: string) {
    return blurredIds.value.has(keyOf(source, id))
  }

  function toast(message: string, kind: ToastItem['kind'] = 'info') {
    const id = ++toastId
    toasts.value.push({ id, message, kind })
    window.setTimeout(() => {
      toasts.value = toasts.value.filter((t) => t.id !== id)
    }, 3200)
  }

  function dismissToast(id: number) {
    toasts.value = toasts.value.filter((t) => t.id !== id)
  }

  return {
    ready,
    bootstrapping,
    bootError,
    settings,
    sources,
    boot,
    enabledSites,
    siteMap,
    languages,
    domains,
    resolvedTheme,
    searchableSites,
    aggregateSiteKeys,
    favoriteKeys,
    libraryVersion,
    libraryCategories,
    toasts,
    searchHistory,
    paletteOpen,
    refreshTick,
    cacheEpoch,
    bootstrap,
    refreshSites,
    updateSettings,
    refreshLibrary,
    applyAppearance,
    isFavorite,
    markFavorite,
    quickToggleFavorite,
    rememberPreview,
    previewOf,
    addSearchHistory,
    removeSearchHistory,
    clearSearchHistory,
    toggleBlur,
    isBlurred,
    toast,
    dismissToast,
    tr,
  }
})
