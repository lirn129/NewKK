<script setup lang="ts">
import { AlertCircle, CheckCircle2, Info } from 'lucide-vue-next'
import { useAppStore } from '../store'

const store = useAppStore()
</script>

<template>
  <Teleport to="body">
    <div class="toast-stack">
      <TransitionGroup name="toast-list">
        <div v-for="item in store.toasts" :key="item.id" class="toast" :class="item.kind" @click="store.dismissToast(item.id)">
          <CheckCircle2 v-if="item.kind === 'success'" />
          <AlertCircle v-else-if="item.kind === 'error'" />
          <Info v-else />
          <span>{{ item.message }}</span>
        </div>
      </TransitionGroup>
    </div>
  </Teleport>
</template>

<style scoped>
.toast-list-leave-active {
  transition: all 0.25s ease;
  position: absolute;
}
.toast-list-leave-to {
  opacity: 0;
  transform: translateY(-10px) scale(0.95);
}
</style>
