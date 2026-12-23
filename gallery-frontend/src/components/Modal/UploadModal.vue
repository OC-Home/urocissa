<script setup lang="ts">
import { computed, onMounted, onUnmounted } from 'vue'
import { useRouter } from 'vue-router'
import { handlePriorityEscape } from '@/script/utils/priorityEscape'
import { useModalStore } from '@/store/modalStore'
import { useUploadStore } from '@/store/uploadStore'

const router = useRouter()
const uploadStore = useUploadStore('mainId')
const modalStore = useModalStore('mainId')

const task = computed(() => uploadStore.summaryTask)
const active = computed(() => task.value !== undefined && uploadStore.running.has(task.value.id))
const title = computed(() => {
  if (active.value) return '正在上传文件'
  if (task.value !== undefined && task.value.completed === task.value.total) return '上传完成'
  return '上传任务待继续'
})
const subtitle = computed(() => {
  const current = task.value
  if (current === undefined) return undefined
  return `已完成 ${current.completed} / ${current.total} 个 · 失败 ${current.failed} 个`
})
const percent = computed(() => task.value === undefined ? 0 : uploadStore.progress(task.value))
const color = computed(() => {
  if (active.value) return 'primary'
  return task.value !== undefined && task.value.completed === task.value.total ? 'success' : 'warning'
})

function pause() {
  if (task.value !== undefined) void uploadStore.pauseTask(task.value.id)
}

function showDetails(): void {
  void router.push({ name: 'upload' })
}

function closePanel(): void {
  modalStore.showUploadModal = false
}

function handleKeydown(event: KeyboardEvent): void {
  handlePriorityEscape(event, closePanel)
}

onMounted(() => {
  window.addEventListener('keydown', handleKeydown, true)
})

onUnmounted(() => {
  window.removeEventListener('keydown', handleKeydown, true)
})
</script>

<template>
  <v-card
    id="upload-vcard"
    class="upload-summary-card mx-auto position-fixed"
    :title="title"
    :subtitle="subtitle"
    variant="elevated"
  >
    <template #prepend>
      <v-progress-circular
        :model-value="percent"
        :color="color"
        size="48"
        width="4"
        class="ma-4"
      >
        {{ percent }}%
      </v-progress-circular>
    </template>

    <v-card-actions class="justify-end px-4 pb-4">
      <v-btn variant="text" prepend-icon="mdi-format-list-bulleted" @click="showDetails">
        查看详情
      </v-btn>
      <v-btn
        v-if="active"
        variant="outlined"
        color="warning"
        @click="pause"
      >
        暂停任务
      </v-btn>
      <v-btn v-else variant="outlined" @click="closePanel">
        关闭
      </v-btn>
    </v-card-actions>
  </v-card>
</template>

<style scoped>
.upload-summary-card {
  left: 24px;
  bottom: 24px;
  z-index: 50000;
  width: min(420px, calc(100vw - 48px));
}
</style>
