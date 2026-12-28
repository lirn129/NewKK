import { invoke } from '@tauri-apps/api/core'
import { openUrl } from '@tauri-apps/plugin-opener'

export class ApiFailure extends Error {
  code: string
  constructor(code: string, message: string) {
    super(message)
    this.code = code
  }
}

export function toApiFailure(error: unknown): ApiFailure {
  if (error instanceof ApiFailure) return error
  if (error && typeof error === 'object') {
    const anyError = error as Record<string, unknown>
    if (typeof anyError.code === 'string' && typeof anyError.message === 'string') {
      return new ApiFailure(anyError.code, anyError.message)
    }
    if (typeof anyError.message === 'string') {
      return new ApiFailure('internal', anyError.message)
    }
  }
  if (typeof error === 'string') {
    try {
      const parsed = JSON.parse(error)
      if (parsed && typeof parsed === 'object' && typeof parsed.message === 'string') {
        return new ApiFailure(String(parsed.code ?? 'internal'), parsed.message)
      }
    } catch {
      /* plain string */
    }
    return new ApiFailure('internal', error)
  }
  return new ApiFailure('internal', '操作失败，请稍后重试')
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (error) {
    throw toApiFailure(error)
  }
}

export interface SiteInfo {
  key: string
  name?: string
  category?: string
  type?: string
  color?: string
  description?: string
  enabled?: boolean
  unavailable?: boolean
  feed?: boolean
  entryFeed?: { key: string; label?: string; options?: unknown[] } | null
  lorebooks?: boolean
  random?: boolean
  resolveLink?: boolean
  accountRequired?: boolean
  accountStatus?: boolean
  reverseOnly?: boolean
  rankingOnly?: boolean
  metadata?: boolean
  search?: boolean
  detail?: boolean
  comments?: boolean
  related?: boolean
  interaction?: boolean
  nativeVideo?: boolean
  webVideo?: boolean
  textChapter?: boolean
  thumbnails?: boolean
  subscription?: boolean
  album?: boolean
  subscriptionUpdates?: boolean
  metadataSearch?: boolean
  rankings?: boolean
  rankingCategories?: string[]
  reverse?: boolean
  reverseCategory?: string
  linkPatterns?: string[]
  idPattern?: string
  favorites?: boolean
  favoriteFolders?: boolean
  favoriteTarget?: boolean
  gameResources?: boolean
  [key: string]: unknown
}

export interface FeedOptionValue {
  value: string | number
  label: string
  color?: string
}

export interface OptionSpec {
  key: string
  label: string
  type?: 'select' | 'multi' | 'number' | 'text' | 'password' | 'switch'
  default?: unknown
  values?: FeedOptionValue[]
  options?: FeedOptionValue[]
  min?: number
  max?: number
  step?: number
  placeholder?: string
  dynamic?: boolean
  dependsOn?: string[]
}

export interface FeedSpec {
  key: string
  label: string
  options?: OptionSpec[]
  commonFilters?: Record<string, unknown>
}

export interface RankingSpec {
  key: string
  label: string
  category?: string
  section?: string
  metric?: string
  kind?: string
  feed?: string
  options?: OptionSpec[]
  dynamic?: boolean
}

export interface AccountField {
  key: string
  label: string
  secret?: boolean
  placeholder?: string
  multiline?: boolean
}

export interface SiteManifest {
  key: string
  name: string
  version?: string
  type?: string
  category?: string
  color?: string
  description?: string
  homepage?: string
  language?: string
  domains?: string[]
  feeds?: FeedSpec[]
  defaultFeed?: string
  searchFilters?: OptionSpec[]
  searchHint?: string
  settings?: OptionSpec[]
  rankings?: RankingSpec[]
  browseLayout?: string
  account?: {
    type?: string
    title?: string
    hint?: string
    required?: boolean
    fields?: AccountField[]
    loginUrl?: string
    cookieUrl?: string
    managedAccount?: boolean
  }
  capabilities?: Record<string, unknown>
}

export interface WorkItem {
  id: string
  title: string
  subtitle?: string
  cover?: string
  coverImages?: string[]
  coverAspect?: number
  pages?: number
  rating?: number
  likes?: number
  views?: number
  language?: string
  category?: string
  badge?: string
  badgeColor?: string
  duration?: number
  uploaded?: string
  tags?: string[]
  authors?: string[]
  uploader?: string
  mediaKind?: string
  workCode?: string
  editions?: string[]
  commentsAvailable?: boolean
  voiceNodeType?: string
  presentation?: string
  url?: string
  /** Source key attached by aggregate lists (not returned by plugins). */
  source?: string
}

export interface WorkPage {
  items?: WorkItem[]
  sections?: { title: string; items: WorkItem[] }[]
  page?: number
  totalPages?: number
  total?: number
  hasNext?: boolean
  cursor?: unknown
}

export interface TagEntry {
  name: string
  keyword?: string
  filters?: Record<string, unknown>
  count?: number
  searchTerm?: string
}

export interface TagGroup {
  namespace?: string
  label?: string
  tags: TagEntry[]
}

export interface ArticleBlock {
  type: 'text' | 'image' | 'video'
  text?: string
  url?: string
  id?: string
  preview?: string
}

export interface WorkDetail extends Omit<WorkItem, 'tags'> {
  tags?: TagGroup[] | string[]
  url?: string
  description?: string
  size?: string
  comments?: number
  chapters?: Chapter[] | null
  singleChapterId?: string
  thumbnails?: (string | { url: string; width?: number; height?: number; offsetX?: number; offsetY?: number })[]
  related?: WorkItem[]
  relatedSections?: { title: string; items: WorkItem[] }[]
  series?: WorkItem[]
  variants?: WorkItem[]
  blocks?: ArticleBlock[]
  authorSearch?: { keyword?: string; filters?: Record<string, unknown>; url?: string }
  tagSearchMaxTerms?: number
  tagSearchMaxLength?: number
}

export interface Chapter {
  id: string
  title: string
}

export interface SettingsValue {
  [key: string]: any
}

export interface BootstrapData {
  version: string
  coreVersion: string
  supportDir: string
  cacheDir: string
  backupDir: string
  mediaPort: number
  settings: SettingsValue
  sources: SiteInfo[]
  languages: { id: string; name: string; translationId: string }[]
  domains: {
    order: string[]
    dimension: Record<string, string[]>
    media: Record<string, string[]>
  }
}

export interface ComicChapterInfo {
  token: string
  count: number
  aspects: number[]
  offline: boolean
  source: string
  work: string
  chapter: string
}

export interface VideoLinesInfo {
  id: string
  options: { label: string; preferred: boolean }[]
  web: string | null
}

export interface PlaybackInfo {
  sid: string
  url: string
  offline: boolean
}

export interface SavedWork {
  source: string
  id: string
  title: string
  favorite: boolean
  downloaded: boolean
  invalidDownload: boolean
  pendingDeletion: string[] | null
  downloadStatus: number | null
  readerMode: number | null
  media: string
  categoryNames: string[]
  historyMs: number | null
  historyChapter: string | null
  historyPage: number
  chapters: Chapter[]
  contentDomain: string | null
  itemKind: string | null
  fraction: number
  historyTimeMs: number | null
  historyPageCount: number | null
  historyPosition: number | null
  summary: WorkItem | null
}

export interface CategoryRow {
  id: number
  name: string
  count: number
  selected: boolean
}

export interface SubscriptionSite {
  key: string
  name: string
  dimensions: { key: string; label: string }[]
}

export interface StorageUsage {
  homeCache: number
  mediaCache: number
  database: number
  backups: number
  downloads: Record<string, number>
  unavailable: number
}

export const api = {
  bootstrap: () => call<BootstrapData>('bootstrap'),
  getSettings: () => call<SettingsValue>('get_settings'),
  updateSettings: (patch: SettingsValue) => call<SettingsValue>('update_settings', { patch }),
  downloadDirectory: () => call<{ path: string; custom: boolean }>('download_directory'),
  refreshSites: () => call<SiteInfo[]>('refresh_sites'),
  siteManifest: (source: string) => call<SiteManifest>('site_manifest', { source }),
  browse: <T = any>(source: string, method: string, args: unknown[], requestId?: string) =>
    call<T>('browse', { source, method, args, requestId: requestId ?? null }),
  cancelRequest: (requestId: string) => call<void>('cancel_request', { requestId }),
  continueWorks: (limit = 12) => call<SavedWork[]>('continue_works', { limit }),
  searchWorkRefs: (query: string, domain = '', linksOnly = false) =>
    call<{ source: string; id: string }[]>('search_work_refs', { query, domain, linksOnly }),
  loadImage: (source: string, url: string) => call<{ url: string }>('load_image', { source, url }),

  openComicChapter: (source: string, work: string, chapter: string, preferOffline = true) =>
    call<ComicChapterInfo>('open_comic_chapter', { source, work, chapter, preferOffline }),
  comicPage: (token: string, index: number, crop = false, preload = false) =>
    call<{ url: string }>('comic_page', { token, index, crop, preload }),
  closeComicChapter: (token: string) => call<void>('close_comic_chapter', { token }),
  novelChapter: (source: string, work: string, chapter: string, preferOffline = true, locale = 'zh-Hans') =>
    call<{ title: string; text: string; paragraphs: string[]; offline: boolean }>('novel_chapter', {
      source,
      work,
      chapter,
      preferOffline,
      locale,
    }),

  videoLines: (source: string, work: string, chapter: string) =>
    call<VideoLinesInfo>('video_lines', { source, work, chapter }),
  playVideo: (source: string, work: string, chapter: string, linesId?: string | null, index = 0, preferOffline = true) =>
    call<PlaybackInfo>('play_video', {
      source,
      work,
      chapter,
      linesId: linesId ?? null,
      index,
      preferOffline,
    }),
  stopVideo: (sid: string) => call<void>('stop_video', { sid }),

  saveWorkSummary: (source: string, summary: WorkItem | WorkDetail) =>
    call<boolean>('save_work_summary', { source, summary }),
  toggleFavorite: (source: string, summary: WorkItem | WorkDetail, favorite: boolean, categories?: number[]) =>
    call<{ favorite: boolean; wasFavorite: boolean; source: string; work: string }>('toggle_favorite', {
      source,
      summary,
      favorite,
      categories: categories ?? null,
    }),
  undoFavorite: (undo: Record<string, unknown>) => call<boolean>('undo_favorite', { undo }),
  isFavorite: (source: string, work: string) => call<boolean>('is_favorite', { source, work }),
  saveComicProgress: (
    source: string,
    work: string,
    chapter: string,
    chapterTitle: string,
    pageIndex: number,
    pageCount: number,
    historyChapterId?: string,
  ) =>
    call<void>('save_comic_progress', {
      source,
      work,
      chapter,
      chapterTitle,
      pageIndex,
      pageCount,
      historyChapterId: historyChapterId ?? chapter,
    }),
  saveVideoProgress: (
    source: string,
    work: string,
    chapter: string,
    chapterTitle: string,
    seconds: number,
    duration: number | null,
  ) =>
    call<void>('save_video_progress', {
      source,
      work,
      chapter,
      chapterTitle,
      seconds,
      duration,
    }),
  detailResume: (source: string, work: string) =>
    call<{ chapterId: string | null; chapterTitle: string | null; page: number; pageCount: number; position: number | null } | null>(
      'detail_resume',
      { source, work },
    ),
  chapterProgress: (source: string, work: string, chapter: string) =>
    call<{ pageIndex: number; pageCount: number; position: number; duration: number | null; read: boolean } | null>(
      'chapter_progress',
      { source, work, chapter },
    ),
  readChapterIds: (source: string, work: string) => call<string[]>('read_chapter_ids', { source, work }),
  markChaptersRead: (source: string, work: string, chapters: Chapter[], read: boolean) =>
    call<void>('mark_chapters_read', { source, work, chapters, read }),

  libraryList: () => call<SavedWork[]>('library_list'),
  favoriteKeys: () => call<[string, string][]>('favorite_keys'),
  libraryCategories: () => call<CategoryRow[]>('library_categories'),
  nameCategory: (id: number | null, name: string) => call<void>('name_category', { id, name }),
  removeCategory: (id: number) => call<void>('remove_category', { id }),
  reorderCategories: (ordered: number[]) => call<void>('reorder_categories', { ordered }),
  editFavoriteCategories: (source: string, work: string, added: number[], removed: number[]) =>
    call<void>('edit_favorite_categories', { source, work, added, removed }),
  removeHistory: (entries: { source: string; work: string }[]) => call<void>('remove_history', { entries }),

  downloadAdd: (payload: {
    source: string
    work: string
    title: string
    media: string
    domain?: string
    cover?: string | null
    singleChapterId?: string | null
    chapters: Chapter[]
    videoLineIndex?: number | null
  }) => call<void>('download_add', { payload }),
  downloadControl: (source: string, work: string, resume: boolean) =>
    call<void>('download_control', { source, work, resume }),
  downloadDelete: (source: string, work: string) => call<boolean>('download_delete', { source, work }),
  downloadInfo: (source: string, work: string) => call<Record<string, any> | null>('download_info', { source, work }),

  setPluginEnabled: (key: string, enabled: boolean) =>
    call<void>('set_plugin_enabled', { key, enabled }),
  movePlugin: (key: string, anchor: string, after: boolean) =>
    call<void>('move_plugin', { key, anchor, after }),
  sourceOptions: (source: string) => call<Record<string, any>>('source_options', { source }),
  setSourceOption: (source: string, name: string, value: unknown) =>
    call<Record<string, any>>('set_source_option', { source, name, value }),
  pluginOptions: (source: string) => call<Record<string, any>>('plugin_options', { source }),
  setPluginOption: (source: string, name: string, value: unknown) =>
    call<Record<string, any>>('set_plugin_option', { source, name, value }),
  siteAccount: (source: string) =>
    call<{ loggedIn: boolean; name: string; configured: boolean }>('site_account', { source }),
  signIn: (source: string, values: Record<string, string>) =>
    call<{ loggedIn: boolean; name: string; configured: boolean }>('sign_in', { source, values }),
  signOut: (source: string) => call<void>('sign_out', { source }),
  clearSiteCookies: (key: string) => call<void>('clear_site_cookies', { key }),

  subscriptionSites: (locale = 'zh-Hans') => call<SubscriptionSite[]>('subscription_sites', { locale }),
  saveSubscription: (payload: {
    original?: string | null
    source: string
    dimension: string
    input: string
    label: string
  }) => call<boolean>('save_subscription', payload),
  checkSubscriptions: (force = false) => call<Record<string, any>>('check_subscriptions', { force }),
  subscriptionUpdates: () => call<any>('subscription_updates'),
  subscriptionTargets: () => call<any[]>('subscription_targets'),
  removeSubscription: (id: string) => call<void>('remove_subscription', { id }),
  removeSubscriptionEvents: (key?: string | null) =>
    call<void>('remove_subscription_events', { key: key ?? null }),
  readAllSubscriptionEvents: () => call<void>('read_all_subscription_events'),

  backupCreate: (password?: string, withCredentials = false, directory?: string) =>
    call<{ file: string }>('backup_create', {
      password: password || null,
      withCredentials,
      directory: directory || null,
    }),
  backupRestore: (file: string, password?: string) =>
    call<{ key: string; url: string }[]>('backup_restore', { file, password: password || null }),
  storageUsage: () => call<StorageUsage>('storage_usage'),
  clearCache: (home = true) => call<void>('clear_cache', { home }),
  openPath: (path: string) => call<void>('open_path', { path }),
  deleteReadDownloads: () => call<number>('delete_read_downloads'),

  dictionaryInventory: () => call<any[]>('dictionary_inventory'),
  officialDictionaries: () => call<any[]>('official_dictionaries'),
  installDictionary: (source: string, locale: string, bytesBase64: string) =>
    call<void>('install_dictionary', { source, locale, bytesBase64 }),
  installOfficialDictionary: (source: string, locale: string) =>
    call<void>('install_official_dictionary', { source, locale }),
  removeDictionary: (source: string, locale: string) => call<void>('remove_dictionary', { source, locale }),
  translateText: (text: string, target: string) => call<string>('translate_text', { text, target }),

  exportComic: (source: string, work: string, format: 'cbz' | 'pdf', directory: string, maxPages = 5000) =>
    call<string[]>('export_comic', { source, work, format, maxPages, directory }),
}

export function openExternal(url: string) {
  if (!url) return
  openUrl(url).catch(() => {
    /* ignore */
  })
}

export function coverFallback(work: WorkItem): string {
  return work.cover || work.coverImages?.find((u) => typeof u === 'string') || ''
}
