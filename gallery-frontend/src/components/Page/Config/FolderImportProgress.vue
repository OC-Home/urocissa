<script setup lang="ts">
import { computed } from 'vue'
import { importErrorPageSize, type FolderImportStatus } from '@/api/fs'

const props = defineProps<{
  status: FolderImportStatus
  page: number
  busy: boolean
  retrying: boolean
}>()
defineEmits<{ page: [page: number]; retry: [] }>()

function reasonText(reason: string) {
  if (reason.includes('Too many open files')) return '同时打开的文件过多，请降低媒体并发量后重试。'
  if (reason.includes('Permission denied')) return '没有读取权限，请检查文件或挂载目录权限。'
  if (reason.includes('No space left')) return '磁盘空间不足。'
  if (reason.includes('No such file')) return '找不到源文件，请确认文件仍在原目录。'
  if (reason.includes('all decoders failed')) return '无法解码图片，请检查文件是否损坏或格式是否受支持。'
  return reason
}

const title = computed(() => {
  const s = props.status
  if (s.state === 'canceled') return '已停止导入'
  if (s.state === 'failed') return '导入失败'
  if (s.state === 'completed') {
    if (s.failed || s.scanErrors) return '已完成，部分项目失败'
    return s.matched ? '导入完成' : '没有找到支持的照片或视频'
  }
  if (s.cancelRequested) return '正在停止，等待当前文件安全收尾'
  return s.scanComplete ? '正在导入' : '正在统计文件'
})
const settled = computed(() => props.status.processed + props.status.failed)
const percent = computed(() => {
  const total = props.status.matched
  return total ? Math.min(100, Math.floor(settled.value * 100 / total)) : 0
})
const scanning = computed(() => props.status.state === 'running' && !props.status.scanComplete)
const counters = computed(() => {
  const s = props.status
  const skipped = s.skipped ?? 0
  return [
    ['已扫描', s.scanned], ['匹配', s.matched], ['等待中', s.queued], ['处理中', s.processing],
    ['新增', s.processed - s.duplicates - skipped], ['重复', s.duplicates],
    ...(skipped ? [['因删除跳过', skipped]] as const : []), ['失败', s.failed], ['已取消', s.canceled]
  ]
})
</script>

<template>
  <v-card-text>
    <v-sheet class="d-flex align-center flex-wrap ga-2 mb-2">
      <v-sheet class="text-title-small" role="status">{{ title }}</v-sheet>
      <v-spacer />
      <v-sheet v-if="!scanning && status.matched" class="text-body-small">
        {{ settled }} / {{ status.matched }} · {{ percent }}%
      </v-sheet>
    </v-sheet>
    <v-progress-linear
      v-if="scanning || status.matched" rounded height="6"
      :color="status.failed ? 'warning' : 'primary'" :model-value="percent"
      :indeterminate="scanning" aria-label="导入进度" />
    <v-sheet class="mt-2 text-body-small text-medium-emphasis text-break">
      {{ status.currentFile || (status.state === 'running'
        ? '并发上限 ' + status.concurrency + ' · 按文件名顺序入库'
        : '上次任务 · ' + status.root) }}
    </v-sheet>
    <v-row dense class="mt-3">
      <v-col v-for="[label, value] in counters" :key="label" cols="6" sm="3">
        <v-sheet border rounded="lg" class="pa-2">
          <v-sheet class="text-body-small text-medium-emphasis">{{ label }}</v-sheet>
          <v-sheet class="text-title-medium">{{ value }}</v-sheet>
        </v-sheet>
      </v-col>
    </v-row>
    <v-alert
      v-if="status.lastScanError" type="warning" variant="tonal" class="mt-3 text-break"
      :title="status.scanErrors ? '目录读取失败 ' + status.scanErrors + ' 次' : '任务异常'"
      :text="reasonText(status.lastScanError)" />
    <v-sheet v-if="status.retryable" class="mt-4">
      <v-sheet class="d-flex align-center flex-wrap ga-2 mb-2">
        <v-sheet class="text-title-small">失败记录（{{ status.retryable }}）</v-sheet>
        <v-spacer />
        <v-btn
          v-if="status.state !== 'running'" prepend-icon="mdi-refresh" size="small"
          color="primary" variant="tonal" :loading="retrying" :disabled="busy" @click="$emit('retry')">
          仅重试失败文件
        </v-btn>
      </v-sheet>
      <v-list lines="three" border rounded="lg" density="compact">
        <v-list-item v-for="item in status.errors" :key="item.path">
          <v-sheet class="text-body-medium text-break">{{ item.path }}</v-sheet>
          <v-sheet class="text-body-small text-medium-emphasis text-break">{{ reasonText(item.reason) }}</v-sheet>
        </v-list-item>
      </v-list>
      <v-pagination
        v-if="status.retryable > importErrorPageSize" :length="Math.ceil(status.retryable / importErrorPageSize)"
        :model-value="page" :total-visible="3" size="small" class="mt-2"
        aria-label="失败记录分页" @update:model-value="$emit('page', $event)" />
    </v-sheet>
  </v-card-text>
</template>
