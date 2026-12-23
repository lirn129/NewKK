<script setup lang="ts">
import { onBeforeUnmount, onMounted } from 'vue'
import { X } from 'lucide-vue-next'

const props = withDefaults(
  defineProps<{
    modelValue: boolean
    title?: string
    width?: string
    subtitle?: string
    closeOnBackdrop?: boolean
  }>(),
  { title: '', width: '560px', subtitle: '', closeOnBackdrop: true },
)

const emit = defineEmits<{ (e: 'update:modelValue', value: boolean): void }>()

function close() {
  emit('update:modelValue', false)
}

function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape' && props.modelValue) {
    event.stopPropagation()
    close()
  }
}

onMounted(() => window.addEventListener('keydown', onKey, true))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey, true))
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div v-if="modelValue" class="modal-backdrop" @mousedown.self="closeOnBackdrop && close()">
        <div class="modal-panel" :style="{ width: `min(${width}, 100%)` }" role="dialog" aria-modal="true">
          <div class="modal-head">
            <div>
              <h3>{{ title }}</h3>
              <div v-if="subtitle" class="faint" style="font-size: 12.5px; margin-top: 4px">{{ subtitle }}</div>
            </div>
            <button class="btn-icon" aria-label="关闭" @click="close"><X /></button>
          </div>
          <div class="modal-body">
            <slot />
          </div>
          <div v-if="$slots.footer" class="modal-foot">
            <slot name="footer" />
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
