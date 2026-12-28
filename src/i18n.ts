import { ref } from 'vue'

type LanguagePack = Record<string, string>

// Simplified Chinese is the source language: every key is already the Chinese
// text, so no pack is needed for it. Other packs are code-split and fetched only
// when selected, keeping ~1.3 MB of translation JSON out of the startup bundle.
const loaders: Record<string, () => Promise<{ default: LanguagePack }>> = {
  'zh-Hant': () => import('./i18n/zh-Hant.json'),
  ja: () => import('./i18n/ja.json'),
  ko: () => import('./i18n/ko.json'),
  en: () => import('./i18n/en.json'),
  es: () => import('./i18n/es.json'),
  ru: () => import('./i18n/ru.json'),
  ar: () => import('./i18n/ar.json'),
}

const packs: Record<string, LanguagePack> = {}

// The only non-identity entries of the Simplified Chinese pack (wording updates).
const zhHansOverrides: Record<string, string> = {
  '书架': '收藏',
  '分类用于整理书架；一部作品可以同时属于多个分类': '分类用于整理收藏；一部作品可以同时属于多个分类',
  '搜索书架': '搜索收藏',
  '下拉检查收藏中连载作品的新章节。自动检查可在“我的 → 书架与下载”中设置。':
    '下拉检查收藏中连载作品的新章节。自动检查可在“我的 → 收藏与下载”中设置。',
  '收藏夹': '收藏',
  '书架与下载': '收藏与下载',
  '书架、历史和账号只保存在这台设备上，可以随时备份或删除。':
    '收藏、历史和账号只保存在这台设备上，可以随时备份或删除。',
  '发现页会为这些分类放上书架。所有分类仍可在发现页顶部切换。':
    '发现页会显示这些分类的作品。所有分类仍可在发现页顶部切换。',
  '这个站点的设置、登录信息与 Cookie 都会被删除。书架中的收藏与下载不受影响。':
    '这个站点的设置、登录信息与 Cookie 都会被删除。收藏和下载内容不受影响。',
  '应用锁需要设置 PIN': '启用应用锁前请设置 PIN',
}

function sourceText(key: string, fallback?: string): string {
  return zhHansOverrides[key] ?? fallback ?? key
}
const loading = new Map<string, Promise<void>>()
const activeLocale = ref('zh-Hans')
const packVersion = ref(0)

export const LANGUAGE_NAMES: { id: string; name: string; flag: string }[] = [
  { id: 'zh-Hans', name: '简体中文', flag: '中' },
  { id: 'zh-Hant', name: '繁體中文', flag: '繁' },
  { id: 'ja', name: '日本語', flag: '日' },
  { id: 'ko', name: '한국어', flag: '韩' },
  { id: 'en', name: 'English', flag: 'EN' },
  { id: 'es', name: 'Español', flag: 'ES' },
  { id: 'ru', name: 'Русский', flag: 'RU' },
  { id: 'ar', name: 'العربية', flag: 'AR' },
]

function supported(locale: string) {
  return locale === 'zh-Hans' || locale in loaders
}

export function ensureLocale(locale: string): Promise<void> {
  if (locale === 'zh-Hans' || packs[locale]) return Promise.resolve()
  const loader = loaders[locale]
  if (!loader) return Promise.resolve()
  let pending = loading.get(locale)
  if (!pending) {
    pending = loader()
      .then((module) => {
        packs[locale] = module.default
        packVersion.value++
      })
      .catch(() => {
        /* fall back to the source keys */
      })
      .finally(() => {
        loading.delete(locale)
      })
    loading.set(locale, pending)
  }
  return pending
}

export function setLocale(locale: string) {
  const next = supported(locale) ? locale : 'zh-Hans'
  activeLocale.value = next
  if (next !== 'zh-Hans') void ensureLocale(next)
  const rtl = next === 'ar'
  document.documentElement.setAttribute('dir', rtl ? 'rtl' : 'ltr')
  document.documentElement.setAttribute('lang', next)
}

export function currentLocale() {
  return activeLocale.value
}

/** Translate a shared NewKK UI key; falls back to the key itself (Simplified Chinese source strings). */
export function tr(key: string, fallback?: string): string {
  void packVersion.value
  const locale = activeLocale.value
  if (locale === 'zh-Hans') return sourceText(key, fallback)
  const pack = packs[locale]
  if (!pack) return sourceText(key, fallback)
  return pack[key] ?? sourceText(key, fallback)
}
