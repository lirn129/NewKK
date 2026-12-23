import type { WorkItem, WorkPage } from './api'

export const CATEGORY_LABELS: Record<string, string> = {
  feed: '吃瓜',
  gallery: '写真',
  illustration: '插画',
  doujin: '本子',
  anime: '里番',
  jav: 'JAV',
  adult: '视频',
  shortvideo: '短视频',
  aiDrama: 'AI短剧',
  recording: '录播',
  live: '直播',
  asmr: '音声',
  novel: '小说',
  tavern: '酒馆',
  onlineGame: '在线游戏',
  game: '游戏',
  other: '社区',
}

export const CATEGORY_COLORS: Record<string, string> = {
  feed: '#f59e0b',
  gallery: '#ec4899',
  illustration: '#a78bfa',
  doujin: '#fb7185',
  anime: '#f97316',
  jav: '#f43f5e',
  adult: '#ef4444',
  shortvideo: '#06b6d4',
  aiDrama: '#8b5cf6',
  recording: '#14b8a6',
  live: '#e11d48',
  asmr: '#38bdf8',
  novel: '#22c55e',
  tavern: '#d946ef',
  onlineGame: '#84cc16',
  game: '#eab308',
  other: '#94a3b8',
}

export const TYPE_LABELS: Record<string, string> = {
  comic: '漫画 / 图集',
  video: '视频',
  voice: '音声',
  novel: '小说',
  tavern: '角色卡',
  game: '游戏',
  article: '图文',
}

export const LANGUAGE_LABELS: Record<string, string> = {
  zh: '中文',
  'zh-cn': '中文',
  'zh-tw': '繁中',
  chinese: '中文',
  'zh-hans': '中文',
  'zh-hant': '繁中',
  japanese: '日语',
  ja: '日语',
  jp: '日语',
  english: '英语',
  en: '英语',
  korean: '韩语',
  ko: '韩语',
  multi: '多语言',
  other: '其他',
}

export function categoryLabel(category?: string | null): string {
  if (!category) return '全部'
  return CATEGORY_LABELS[category] ?? category
}

export function categoryColor(category?: string | null): string {
  return CATEGORY_COLORS[category ?? ''] ?? '#8b7bff'
}

export function languageLabel(language?: string | null): string {
  if (!language) return ''
  return LANGUAGE_LABELS[language.toLowerCase()] ?? language
}

export function mediaKindOf(work: WorkItem, siteType?: string): string {
  if (work.mediaKind) return work.mediaKind
  if (siteType === 'article' || (work as any).blocks || work.presentation === 'post') return 'article'
  return siteType ?? 'comic'
}

export function formatBytes(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let value = bytes
  let index = 0
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024
    index++
  }
  return `${value >= 100 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`
}

export function formatDuration(seconds: number | null | undefined): string {
  if (!seconds || seconds <= 0 || !Number.isFinite(seconds)) return ''
  const s = Math.floor(seconds)
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  const sec = s % 60
  const pad = (n: number) => String(n).padStart(2, '0')
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`
}

export function formatCount(count: number | null | undefined): string {
  if (count == null || Number.isNaN(count)) return ''
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1)}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1)}万`
  if (count >= 1000) return `${(count / 1000).toFixed(1)}k`
  return String(count)
}

export function formatDateTime(ms?: number | string | null): string {
  if (ms == null) return ''
  const date = typeof ms === 'number' ? new Date(ms) : new Date(String(ms))
  if (Number.isNaN(date.getTime())) return String(ms)
  const now = Date.now()
  const diff = now - date.getTime()
  if (diff >= 0 && diff < 60_000) return '刚刚'
  if (diff >= 0 && diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`
  if (diff >= 0 && diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} 小时前`
  if (diff >= 0 && diff < 7 * 86_400_000) return `${Math.floor(diff / 86_400_000)} 天前`
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return y === new Date().getFullYear() ? `${m}-${d}` : `${y}-${m}-${d}`
}

export function hexToRgba(hex: string | undefined, alpha: number): string {
  if (!hex) return `rgba(139,123,255,${alpha})`
  const normalized = hex.replace('#', '')
  const full = normalized.length === 3 ? normalized.split('').map((c) => c + c).join('') : normalized
  const value = Number.parseInt(full, 16)
  if (Number.isNaN(value) || full.length !== 6) return `rgba(139,123,255,${alpha})`
  const r = (value >> 16) & 255
  const g = (value >> 8) & 255
  const b = value & 255
  return `rgba(${r},${g},${b},${alpha})`
}

export function initialOf(name?: string): string {
  const trimmed = (name ?? '').trim()
  if (!trimmed) return '?'
  return Array.from(trimmed)[0]!.toUpperCase()
}

export function progressOf(work: WorkItem): number {
  const anyWork = work as Record<string, any>
  if (typeof anyWork._progress === 'number') return anyWork._progress
  return 0
}

export function errorText(error: unknown): string {
  if (!error) return '操作失败'
  const anyError = error as Record<string, any>
  return anyError.message || anyError.code || String(error)
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value))
}

export function uid(prefix = 'id'): string {
  return `${prefix}_${Math.random().toString(36).slice(2, 10)}${Date.now().toString(36)}`
}


/** Normalize a plugin WorkPage (`items` or `sections[].items`) into a unique item list. */
export function workPageItems(page: WorkPage | null | undefined): WorkItem[] {
  if (!page) return []
  const out: WorkItem[] = []
  const seen = new Set<string>()
  const push = (list?: WorkItem[]) => {
    for (const work of list ?? []) {
      if (!work || !work.id || !work.title || seen.has(work.id)) continue
      seen.add(work.id)
      out.push(work)
    }
  }
  push(page.items)
  for (const section of page.sections ?? []) push(section.items)
  return out
}

/** Build plugin request options from the declared defaults of a feed's option specs. */
export function defaultOptionsFor(specs: any[] | undefined): Record<string, any> {
  const out: Record<string, any> = {}
  const seen = new Set<string>()
  for (const spec of specs ?? []) {
    if (!spec || typeof spec.key !== 'string' || seen.has(spec.key)) continue
    seen.add(spec.key)
    const type = spec.type ?? 'select'
    if (spec.default !== undefined) out[spec.key] = spec.default
    else if (type === 'select') {
      const first = (spec.values ?? spec.options ?? [])[0]
      if (first) out[spec.key] = first.value
    } else if (type === 'multi') out[spec.key] = []
    else if (type === 'switch') out[spec.key] = false
  }
  return out
}
