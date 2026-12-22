<script setup lang="ts">
import { computed } from 'vue'
import type { UploadStatus } from '@/store/uploadStore'

const props = defineProps<{
  status: UploadStatus
  loaded: number
  total: number
}>()

const progress = computed(() => {
  if (props.total <= 0) return 0
  return Math.min(100, Math.round((props.loaded / props.total) * 100))
})

const statusLabel = computed(() => {
  switch (props.status) {
    case 'pending':
      return '等待上传'
    case 'uploading':
      return '上传中'
    case 'processing':
      return '处理中'
    case 'success':
      return '已完成'
    case 'error':
      return '失败'
    case 'canceled':
      return '已取消'
  }
})

const statusColor = computed(() => {
  switch (props.status) {
    case 'success':
      return 'success'
    case 'error':
      return 'error'
    case 'canceled':
      return 'warning'
    case 'processing':
      return 'secondary'
    case 'uploading':
      return 'primary'
    case 'pending':
      return 'secondary'
  }
})

const statusIcon = computed(() => {
  switch (props.status) {
    case 'success':
      return 'mdi-check'
    case 'error':
      return 'mdi-alert-circle-outline'
    case 'canceled':
      return 'mdi-cancel'
    case 'processing':
      return 'mdi-cog-outline'
    case 'uploading':
      return 'mdi-upload'
    case 'pending':
      return 'mdi-clock-outline'
  }
})
</script>

<template>
  <v-progress-linear
    v-if="status === 'uploading'"
    :model-value="progress"
    color="primary"
    height="20"
    rounded
    striped
  >
    <template #default>
      <v-sheet color="surface" rounded class="px-1 text-caption font-weight-medium">{{ progress }}%</v-sheet>
    </template>
  </v-progress-linear>

  <v-progress-linear
    v-else-if="status === 'processing'"
    color="secondary"
    height="20"
    indeterminate
    rounded
  >
    <template #default>
      <v-sheet color="surface" rounded class="px-1 text-caption font-weight-medium">{{ statusLabel }}</v-sheet>
    </template>
  </v-progress-linear>

  <v-chip v-else :color="statusColor" size="small" label>
    <v-icon start :icon="statusIcon" />
    {{ statusLabel }}
  </v-chip>
</template>
