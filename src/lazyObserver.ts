/**
 * One shared IntersectionObserver for every lazy-loaded image card.
 * Creating one observer per AsyncImage instance (hundreds of cards) adds
 * unnecessary observation bookkeeping and WebKit overhead.
 */
const callbacks = new WeakMap<Element, () => void>()
let observer: IntersectionObserver | null = null

function ensureObserver(): IntersectionObserver | null {
  if (observer || typeof IntersectionObserver === 'undefined') return observer
  observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue
        const callback = callbacks.get(entry.target)
        if (!callback) continue
        callbacks.delete(entry.target)
        observer?.unobserve(entry.target)
        callback()
      }
    },
    { rootMargin: '700px 300px' },
  )
  return observer
}

/** Observe an element once; returns a cleanup function. */
export function observeOnce(element: Element, callback: () => void): () => void {
  const shared = ensureObserver()
  if (!shared) {
    callback()
    return () => {}
  }
  callbacks.set(element, callback)
  shared.observe(element)
  let active = true
  return () => {
    if (!active) return
    active = false
    callbacks.delete(element)
    shared.unobserve(element)
  }
}
