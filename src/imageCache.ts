import { api } from './api'

/**
 * Shared image resolution queue and cache.
 *
 * This state deliberately lives at module scope instead of inside AsyncImage:
 * every mounted <AsyncImage> used to own its own six-slot queue and cache, so a
 * grid of 100 cards could issue 100 concurrent `load_image` calls and duplicate
 * work for the same URL. Sharing one bounded queue deduplicates in-flight loads
 * and keeps backend concurrency at six regardless of how many cards are visible.
 */
const MAX_CACHE_ENTRIES = 1500
const MAX_CONCURRENT_LOADS = 6

const resolvedCache = new Map<string, string>()
const pendingCache = new Map<string, Promise<string>>()
let activeLoads = 0
const queue: (() => void)[] = []

function cacheKey(source: string, url: string) {
  return `${source}|${url}`
}

function remember(key: string, url: string) {
  if (resolvedCache.has(key)) resolvedCache.delete(key)
  resolvedCache.set(key, url)
  while (resolvedCache.size > MAX_CACHE_ENTRIES) {
    const oldest = resolvedCache.keys().next().value
    if (oldest === undefined) break
    resolvedCache.delete(oldest)
  }
}

function pump() {
  while (activeLoads < MAX_CONCURRENT_LOADS && queue.length > 0) {
    const task = queue.shift()!
    activeLoads++
    task()
  }
}

function schedule<T>(job: () => Promise<T>): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    queue.push(() => {
      job()
        .then(resolve, reject)
        .finally(() => {
          activeLoads--
          pump()
        })
    })
    pump()
  })
}

export function cachedImageUrl(source: string, url: string): string | undefined {
  return resolvedCache.get(cacheKey(source, url))
}

export function forgetImageUrl(source: string, url: string) {
  const key = cacheKey(source, url)
  resolvedCache.delete(key)
  pendingCache.delete(key)
}

export function loadImageUrl(source: string, url: string, force = false): Promise<string> {
  if (!url) return Promise.reject(new Error('empty image url'))
  const key = cacheKey(source, url)
  if (!force) {
    const hit = resolvedCache.get(key)
    if (hit) return Promise.resolve(hit)
  }
  let promise = force ? undefined : pendingCache.get(key)
  if (!promise) {
    promise = schedule(() => api.loadImage(source, url)).then((result) => result.url)
    if (!force) pendingCache.set(key, promise)
  }
  return promise.then(
    (resolved) => {
      if (pendingCache.get(key) === promise) pendingCache.delete(key)
      remember(key, resolved)
      return resolved
    },
    (error) => {
      if (pendingCache.get(key) === promise) pendingCache.delete(key)
      throw error
    },
  )
}
