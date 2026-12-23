<script setup lang="ts">
import { computed } from 'vue'
import type { ReindexJobState, ReindexJobStatus, ReindexOperation } from '@/api/reindex'
import { reindexProgress } from '@/api/reindex'

const props = defineProps<{
  job: ReindexJobStatus
  canceling: boolean
  readOnly?: boolean
}>()

const emit = defineEmits<{
  cancel: [jobId: string]
}>()

const labels: Record<ReindexJobState, string> = {
  queued: '排队中',
  running: '处理中',
  completed: '已完成',
  completedWithErrors: '已完成，有错误',
  canceled: '已取消',
  failed: '失败'
}

const colors: Record<ReindexJobState, string> = {
  queued: 'info',
  running: 'primary',
  completed: 'success',
  completedWithErrors: 'warning',
  canceled: 'secondary',
  failed: 'error'
}

const icons: Record<ReindexJobState, string> = {
  queued: 'mdi-clock-outline',
  running: 'mdi-progress-wrench',
  completed: 'mdi-check',
  completedWithErrors: 'mdi-alert-outline',
  canceled: 'mdi-cancel',
  failed: 'mdi-close'
}

const operationLabels: Record<ReindexOperation, string> = {
  exif: 'EXIF 与视频流元数据',
  dimensions: '宽高尺寸',
  fileSize: '文件大小',
  thumbnail: '缩略图',
  visualHashes: '视觉哈希',
  videoCompression: '视频压缩',
  clearTags: '清空所有标签'
}

const stageLabels: Record<string, string | undefined> = {
  ...operationLabels,
  metadata: operationLabels.exif,
  publish: '写入结果',
  job: '执行任务',
  location: '读取和解析拍摄位置'
}

const progress = computed(() => reindexProgress(props.job))
const stateLabel = computed(() => labels[props.job.state])
const stateColor = computed(() => colors[props.job.state])
const stateIcon = computed(() => icons[props.job.state])
const canCancel = computed(() => props.job.state === 'queued' || props.job.state === 'running')
const title = computed(() =>
  props.job.queuePosition === null
    ? stateLabel.value
    : `${stateLabel.value} · 排队第 ${props.job.queuePosition} 位`
)
const subtitle = computed(() => {
  const timestamp = new Date(props.job.startedAt ?? props.job.createdAt).toLocaleString('zh-CN')
  return `${timestamp} · ${props.job.total.toLocaleString('zh-CN')} 项媒体`
})
const progressSummary = computed(
  () =>
    `已处理 ${props.job.processed.toLocaleString('zh-CN')} / ${props.job.total.toLocaleString('zh-CN')} 项 · ${progress.value}%`
)
const resultsSummary = computed(
  () =>
    `成功 ${props.job.succeeded.toLocaleString('zh-CN')} 项 · 失败 ${props.job.failed.toLocaleString('zh-CN')} 项 · 跳过 ${props.job.skipped.toLocaleString('zh-CN')} 项`
)
const operationsSummary = computed(() =>
  props.job.locationJob === true
    ? '读取拍摄位置并聚类'
    : props.job.operations.map((operation) => operationLabels[operation]).join(' · ')
)
const shortId = (objectId: string) =>
  objectId === 'unknown' ? '未知媒体' : `${objectId.slice(0, 10)}…`
</script>

<template>
  <v-list border rounded="lg" bg-color="transparent" :lines="false" class="pa-0 mb-4">
    <v-list-item class="py-2">
      <template #prepend>
        <v-avatar :color="stateColor" variant="tonal" size="38">
          <v-icon :icon="stateIcon" size="20" />
        </v-avatar>
      </template>

      <v-list-item-title class="text-wrap">{{ title }}</v-list-item-title>
      <v-list-item-subtitle class="text-wrap">{{ subtitle }}</v-list-item-subtitle>

      <template #append>
        <v-btn
          v-if="canCancel"
          :text="job.cancelRequested ? '正在取消…' : '取消'"
          size="small"
          variant="tonal"
          color="warning"
          :loading="canceling"
          :disabled="job.cancelRequested || readOnly"
          @click="emit('cancel', job.jobId)"
        />
      </template>
    </v-list-item>

    <v-divider />

    <v-list-item class="py-2">
      <template #prepend>
        <v-icon icon="mdi-progress-check" />
      </template>
      <v-list-item-title>进度</v-list-item-title>
      <v-list-item-subtitle class="text-wrap">{{ progressSummary }}</v-list-item-subtitle>
      <v-progress-linear
        :model-value="progress"
        :indeterminate="job.state === 'queued'"
        :color="stateColor"
        rounded
        height="6"
        class="mt-2"
      />
    </v-list-item>

    <v-divider />

    <v-list-item prepend-icon="mdi-chart-box-outline" class="py-2">
      <v-list-item-title>结果</v-list-item-title>
      <v-list-item-subtitle class="text-wrap">{{ resultsSummary }}</v-list-item-subtitle>
    </v-list-item>

    <v-divider />

    <v-list-item prepend-icon="mdi-tools" class="py-2">
      <v-list-item-title>操作</v-list-item-title>
      <v-list-item-subtitle class="text-wrap">{{ operationsSummary }}</v-list-item-subtitle>
    </v-list-item>

    <template v-if="job.errors.length > 0">
      <v-divider />
      <v-list-subheader title="最近的错误" color="error" />
      <v-divider />

      <template v-for="(error, index) in job.errors" :key="`${error.objectId}-${error.stage}`">
        <v-list-item class="py-2">
          <template #prepend>
            <v-icon icon="mdi-alert-circle-outline" color="error" />
          </template>
          <v-list-item-title class="text-wrap">{{ stageLabels[error.stage] ?? error.stage }}</v-list-item-title>
          <v-list-item-subtitle class="text-wrap text-break">
            {{ shortId(error.objectId) }} · {{ error.message }}
          </v-list-item-subtitle>
        </v-list-item>
        <v-divider v-if="index < job.errors.length - 1" />
      </template>
    </template>
  </v-list>
</template>
