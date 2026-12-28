<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ImageOff } from 'lucide-vue-next'
import { cachedImageUrl, forgetImageUrl, loadImageUrl } from '../imageCache'
import { observeOnce } from '../lazyObserver'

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
let stopObserving: (() => void) | null = null
let disposed = false
let requestId = 0

async function resolveImage(force = false) {
  if (!props.url) {
    failed.value = true
    return
  }
  const currentRequest = ++requestId
  const source = props.source
  const url = props.url
  if (!force) {
    const hit = cachedImageUrl(source, url)
    if (hit) {
      resolved.value = hit
      return
    }
  }
  failed.value = false
  loaded.value = false
  try {
    const result = await loadImageUrl(source, url, force)
    if (disposed || currentRequest !== requestId) return
    if (result) {
      resolved.value = result
    }
  } catch {
    if (disposed || currentRequest !== requestId) return
    failed.value = true
    emit('failed')
  }
}

function startObserving() {
  if (props.eager || !root.value || typeof IntersectionObserver === 'undefined') {
    visible.value = true
    return
  }
  stopObserving = observeOnce(root.value, () => {
    stopObserving = null
    visible.value = true
  })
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
    forgetImageUrl(props.source, props.url)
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
    const hit = cachedImageUrl(props.source, props.url)
    if (hit) resolved.value = hit
    else void resolveImage()
  }
})

onBeforeUnmount(() => {
  disposed = true
  stopObserving?.()
  stopObserving = null
})

watch(
  () => [props.source, props.url],
  () => {
    retried = false
    loaded.value = false
    failed.value = false
    resolved.value = ''
    if (props.url && cachedImageUrl(props.source, props.url)) {
      resolved.value = cachedImageUrl(props.source, props.url)!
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
      decoding="async"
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
