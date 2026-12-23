<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ImageOff } from 'lucide-vue-next'
import { api } from '../api'

const props = withDefaults(
  defineProps<{
    source: string
    url: string
    alt?: string
    eager?: boolean
    fit?: 'cover' | 'contain'
  }>(),
  { alt: '', eager: false, fit: 'cover' },
)

const emit = defineEmits<{ (e: 'loaded'): void; (e: 'failed'): void }>()

const root = ref<HTMLElement | null>(null)
const resolved = ref('')
const loaded = ref(false)
const failed = ref(false)
const visible = ref(props.eager)
let observer: IntersectionObserver | null = null
let disposed = false

const resolvedCache = new Map<string, string>()
const pendingCache = new Map<string, Promise<string>>()
let activeLoads = 0
const queue: (() => void)[] = []

function pump() {
  while (activeLoads < 6 && queue.length > 0) {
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

function cacheKey() {
  return `${props.source}|${props.url}`
}

async function resolveImage(force = false) {
  if (!props.url) {
    failed.value = true
    return
  }
  const key = cacheKey()
  if (!force && resolvedCache.has(key)) {
    resolved.value = resolvedCache.get(key)!
    return
  }
  failed.value = false
  loaded.value = false
  let promise = force ? undefined : pendingCache.get(key)
  if (!promise) {
    promise = schedule(async () => {
      const result = await api.loadImage(props.source, props.url)
      return result.url
    })
    pendingCache.set(key, promise)
  }
  try {
    const url = await promise
    pendingCache.delete(key)
    resolvedCache.set(key, url)
    if (!disposed) {
      resolved.value = url
    }
  } catch {
    pendingCache.delete(key)
    if (!disposed) {
      failed.value = true
      emit('failed')
    }
  }
}

function startObserving() {
  if (props.eager || typeof IntersectionObserver === 'undefined') {
    visible.value = true
    return
  }
  observer = new IntersectionObserver(
    (entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        visible.value = true
        observer?.disconnect()
        observer = null
      }
    },
    { rootMargin: '700px 300px' },
  )
  if (root.value) observer.observe(root.value)
}

function onLoad() {
  loaded.value = true
  emit('loaded')
}

let retried = false
function onError() {
  if (!retried && props.url) {
    retried = true
    resolved.value = ''
    loaded.value = false
    resolvedCache.delete(cacheKey())
    void resolveImage(true)
    return
  }
  failed.value = true
  emit('failed')
}

onMounted(() => {
  retried = false
  startObserving()
  if (visible.value && props.url) {
    if (resolvedCache.has(cacheKey())) resolved.value = resolvedCache.get(cacheKey())!
    else void resolveImage()
  }
})

onBeforeUnmount(() => {
  disposed = true
  observer?.disconnect()
})

watch(
  () => [props.source, props.url],
  () => {
    retried = false
    loaded.value = false
    failed.value = false
    resolved.value = ''
    if (props.url && resolvedCache.has(cacheKey())) {
      resolved.value = resolvedCache.get(cacheKey())!
    } else if (visible.value) {
      void resolveImage()
    }
  },
)

watch(visible, (value) => {
  if (value) void resolveImage()
})
</script>

<template>
  <div ref="root" class="async-image">
    <img
      v-if="resolved && !failed"
      :src="resolved"
      :alt="alt"
      :class="{ loaded }"
      :style="{ objectFit: fit === 'contain' ? 'contain' : 'cover' }"
      draggable="false"
      @load="onLoad"
      @error="onError"
    />
    <slot v-else name="placeholder">
      <div class="img-placeholder">
        <ImageOff />
      </div>
    </slot>
  </div>
</template>
