<script setup lang="ts">
import { computed } from 'vue'
import type { UploadFileDescription } from '@/api/uploadTasks'
import type { UploadTransfer } from '@/store/uploadStore'

const props = defineProps<{ file: UploadFileDescription; transfer?: UploadTransfer }>()
const percent = computed(() => props.file.completed === true ? 100 : props.transfer?.percent ?? 0)
const label = computed(() => {
  if (props.file.completed === true) return '已完成'
  if (props.transfer?.processing === true) return '服务器处理中'
  if (props.transfer !== undefined) return '上传中'
  if (props.file.error !== undefined) return '失败'
  return '待上传'
})
</script>

<template>
  <v-list-item-subtitle class="text-wrap text-break mt-1">
    {{ label }} · {{ percent }}%
    <template v-if="file.error && !transfer"> · {{ file.error }}</template>
  </v-list-item-subtitle>
  <v-progress-linear
    v-if="transfer"
    :model-value="percent"
    :indeterminate="transfer.processing"
    color="primary"
    rounded
    height="4"
    class="mt-1"
    aria-label="文件上传进度"
  />
</template>
