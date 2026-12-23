<script setup lang="ts">
import { computed } from 'vue'
import type { UploadTask } from '@/api/uploadTasks'
import { useUploadStore } from '@/store/uploadStore'
import UploadQueueTable from './UploadQueueTable.vue'

const props = defineProps<{ task: UploadTask; expanded: boolean; readOnly: boolean }>()
const emit = defineEmits<{ toggleDetails: [] }>()
const store = useUploadStore('mainId')
const running = computed(() => store.running.has(props.task.id))
const changing = computed(() => store.changing.has(props.task.id))
const complete = computed(() => props.task.completed === props.task.total)
const paused = computed(() => props.task.paused)
const files = computed(() => store.details.get(props.task.id))
const missing = computed(() => store.missing.get(props.task.id) ?? 0)
const notice = computed(() => store.notices.get(props.task.id))
const status = computed(() => {
  if (complete.value) return '已完成'
  if (running.value) return '上传中'
  if (paused.value) return '已暂停'
  return props.task.failed > 0 ? '有文件待重试' : '待继续'
})
const color = computed(() => {
  if (complete.value) return 'success'
  if (running.value) return 'primary'
  if (props.task.failed > 0) return 'warning'
  return 'secondary'
})
const displayDate = computed(() => new Date(props.task.createdAt).toLocaleString('zh-CN'))
const progress = computed(() => store.progress(props.task))
const summary = computed(() => {
  const { completed, total, failed } = props.task
  return `已完成 ${completed.toLocaleString()} / ${total.toLocaleString()} 个 · ${progress.value}%` +
    (failed > 0 ? ` · 失败 ${failed.toLocaleString()} 个` : '')
})
</script>

<template>
  <v-list border rounded="lg" bg-color="transparent" :lines="false" class="pa-0 mb-4">
    <v-list-item class="py-3" :title="status" :subtitle="displayDate">
      <template #prepend>
        <v-avatar :color="color" variant="tonal" size="38">
          <v-icon :icon="complete ? 'mdi-check' : running ? 'mdi-cloud-upload-outline' : 'mdi-clock-outline'" />
        </v-avatar>
      </template>
      <v-list-item-subtitle class="text-wrap mt-2">{{ summary }}</v-list-item-subtitle>
      <v-progress-linear
        :model-value="progress"
        :color="color"
        rounded
        height="6"
        class="mt-2"
        aria-label="任务总进度"
      />
    </v-list-item>

    <v-list-item v-if="notice || missing > 0" class="py-2">
      <v-alert v-if="notice" type="warning" variant="tonal" density="compact" :text="notice" />
      <v-alert v-if="missing > 0" type="info" variant="tonal" density="compact" :class="{ 'mt-2': notice }">
        还有 {{ missing.toLocaleString() }} 个文件需要重新选择。可以重新选择整批，已上传的文件会自动跳过。
        <v-btn
          class="mt-2"
          variant="tonal"
          color="primary"
          text="重新选择文件"
          :disabled="running || changing || readOnly"
          @click="store.reselectFiles(task.id)"
        />
      </v-alert>
    </v-list-item>

    <v-list-item class="py-2">
      <v-sheet color="transparent" class="d-flex align-center flex-wrap ga-2">
        <v-btn
          v-if="running"
          variant="tonal"
          color="warning"
          prepend-icon="mdi-pause"
          text="暂停任务"
          :disabled="changing"
          @click="store.pauseTask(task.id)"
        />
        <v-btn
          v-else-if="!complete"
          variant="tonal"
          color="primary"
          prepend-icon="mdi-play"
          text="继续任务"
          :loading="changing && !expanded"
          :disabled="readOnly || changing"
          @click="store.resumeTask(task.id)"
        />
        <v-btn
          variant="text"
          prepend-icon="mdi-format-list-bulleted"
          :text="expanded ? '收起文件' : '文件详情'"
          :aria-expanded="expanded"
          @click="emit('toggleDetails')"
        />
      </v-sheet>
    </v-list-item>

    <template v-if="expanded">
      <v-divider />
      <v-progress-linear v-if="changing && !files" indeterminate color="primary" aria-label="正在读取文件" />
      <UploadQueueTable v-else-if="files" :task-id="task.id" :files="files" />
      <v-list-item v-else>
        <v-btn variant="text" text="重新读取文件详情" @click="store.loadDetails(task.id)" />
      </v-list-item>
    </template>
  </v-list>
</template>
