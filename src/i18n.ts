import { ref } from 'vue'
import zhHans from './i18n/zh-Hans.json'
import zhHant from './i18n/zh-Hant.json'
import ja from './i18n/ja.json'
import ko from './i18n/ko.json'
import en from './i18n/en.json'
import es from './i18n/es.json'
import ru from './i18n/ru.json'
import ar from './i18n/ar.json'

export const LANGUAGE_PACKS: Record<string, Record<string, string>> = {
  'zh-Hans': zhHans,
  'zh-Hant': zhHant,
  ja,
  ko,
  en,
  es,
  ru,
  ar,
}

export const LANGUAGE_NAMES: { id: string; name: string; flag: string }[] = [
  { id: 'zh-Hans', name: '简体中文', flag: '中' },
  { id: 'zh-Hant', name: '繁體中文', flag: '繁' },
  { id: 'ja', name: '日本語', flag: '日' },
  { id: 'ko', name: '한국어', flag: '한' },
  { id: 'en', name: 'English', flag: 'EN' },
  { id: 'es', name: 'Español', flag: 'ES' },
  { id: 'ru', name: 'Русский', flag: 'RU' },
  { id: 'ar', name: 'العربية', flag: 'AR' },
]

const activeLocale = ref('zh-Hans')

export function setLocale(locale: string) {
  activeLocale.value = LANGUAGE_PACKS[locale] ? locale : 'zh-Hans'
  const rtl = activeLocale.value === 'ar'
  document.documentElement.setAttribute('dir', rtl ? 'rtl' : 'ltr')
  document.documentElement.setAttribute('lang', activeLocale.value)
}

export function currentLocale() {
  return activeLocale.value
}

/** Translate a shared NewKK UI key; falls back to the key itself (Simplified Chinese source strings). */
export function tr(key: string, fallback?: string): string {
  if (activeLocale.value === 'zh-Hans') return key
  const pack = LANGUAGE_PACKS[activeLocale.value] ?? LANGUAGE_PACKS['zh-Hans']
  return pack[key] ?? fallback ?? key
}
