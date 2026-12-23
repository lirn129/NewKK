<script setup lang="ts">
import { ArrowRight } from 'lucide-vue-next'

withDefaults(
  defineProps<{
    title: string
    subtitle?: string
    actionText?: string
    compact?: boolean
  }>(),
  { subtitle: '', actionText: '', compact: false },
)
const emit = defineEmits<{ (e: 'action'): void }>()
</script>

<template>
  <div class="section-header" :class="{ compact }">
    <div class="sh-left">
      <div class="sh-icon" v-if="$slots.icon"><slot name="icon" /></div>
      <div>
        <h2 class="section-title">{{ title }}</h2>
        <p v-if="subtitle" class="sh-sub">{{ subtitle }}</p>
      </div>
    </div>
    <div class="sh-right">
      <slot name="extra" />
      <button v-if="actionText" class="sh-action" @click="emit('action')">
        {{ actionText }} <ArrowRight />
      </button>
    </div>
  </div>
</template>

<style scoped>
.section-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  margin: 30px 0 14px;
}
.section-header.compact {
  margin: 0 0 10px;
}
.sh-left {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}
.sh-icon {
  width: 34px;
  height: 34px;
  border-radius: 11px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}
.sh-icon :deep(svg) {
  width: 17px;
  height: 17px;
}
.sh-sub {
  margin-top: 2px;
  font-size: 12.5px;
  color: var(--text-3);
}
.sh-right {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-shrink: 0;
}
.sh-action {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 32px;
  padding: 0 10px;
  border-radius: 10px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-2);
  transition: all 0.2s;
}
.sh-action:hover {
  background: var(--hover);
  color: var(--accent);
}
.sh-action svg {
  width: 14px;
  height: 14px;
  transition: transform 0.2s;
}
.sh-action:hover svg {
  transform: translateX(2px);
}
</style>
