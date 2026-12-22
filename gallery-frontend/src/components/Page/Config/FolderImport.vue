<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  cancelFolderImport, getFolderImportStatus, retryFolderImport, startFolderImport,
  type FolderImportStatus
} from '@/api/fs'
import { useMessageStore } from '@/store/messageStore'
import { tryWithMessageStore } from '@/script/utils/try_catch'
import ServerFilePicker from './ServerFilePicker.vue'
import FolderImportProgress from './FolderImportProgress.vue'

const messages = useMessageStore('mainId')
const selectedPath = ref('')
const showFilePicker = ref(false)
const action = ref<'start' | 'stop' | 'retry'>()
const status = ref<FolderImportStatus>()
const page = ref(1)
const failed = ref(false)
const busy = computed(() => status.value?.state === 'running' || !!action.value)
let timer: number | undefined
let request = 0
let disposed = false

async function refresh(nextPage = page.value) {
  if (disposed) return
  window.clearTimeout(timer)
  const id = ++request
  const result = await tryWithMessageStore('mainId', () => getFolderImportStatus(nextPage))
  if (id !== request) return
  failed.value = !result
  if (result) {
    if (nextPage !== 1 && (result.jobId !== status.value?.jobId || !result.errors.length)) {
      await refresh(1)
      return
    }
    status.value = result
    page.value = nextPage
  }
  if (status.value?.state === 'running' || !result) {
    timer = window.setTimeout(() => { void refresh() }, result ? 900 : 3000)
  }
}

async function submit(kind: 'start' | 'stop' | 'retry') {
  const job = status.value
  if (!job || action.value) return
  if (kind === 'start' && !selectedPath.value) return
  action.value = kind
  try {
    const ok = await tryWithMessageStore('mainId', async () => {
      if (kind === 'start') await startFolderImport(selectedPath.value)
      if (kind === 'stop') await cancelFolderImport(job.jobId)
      if (kind === 'retry') await retryFolderImport(job.jobId)
      return true
    })
    if (ok === true) {
      if (kind === 'stop') messages.info('已请求停止导入')
      else messages.success(kind === 'retry' ? '正在重试失败文件' : '文件夹导入已开始')
    }
    await refresh(1)
  } finally {
    action.value = undefined
  }
}
onMounted(() => { void refresh() })
onBeforeUnmount(() => {
  disposed = true
  request++
  window.clearTimeout(timer)
})
</script>

<template>
  <v-col cols="12">
    <v-card border rounded="lg" flat>
      <v-card-title class="font-weight-bold">一次性导入</v-card-title>
      <v-divider class="mb-2" />
      <v-card-text class="pb-1">
        <v-sheet class="text-label-large text-medium-emphasis mb-1">导入目录</v-sheet>
        <v-sheet class="text-body-medium text-break">
          {{ status?.state === 'running' ? status.root : selectedPath || '还没有选择目录' }}
        </v-sheet>
      </v-card-text>
      <v-card-actions class="px-4 flex-wrap justify-end">
        <v-btn
          variant="tonal" prepend-icon="mdi-folder-search-outline"
          :disabled="busy" @click="showFilePicker = true">选择目录</v-btn>
        <v-btn
          v-if="status?.state === 'running'" variant="outlined" color="warning"
          prepend-icon="mdi-stop" :loading="action === 'stop'" :disabled="status.cancelRequested"
          @click="submit('stop')">{{ status.cancelRequested ? '正在停止' : '停止导入' }}</v-btn>
        <v-btn
          v-else color="primary" variant="flat" prepend-icon="mdi-play"
          :disabled="!selectedPath || !status || busy" :loading="action === 'start'"
          @click="submit('start')">开始扫描</v-btn>
      </v-card-actions>
      <v-divider />
      <v-alert v-if="failed" type="error" variant="tonal" class="ma-4" title="获取进度失败，正在重试" />
      <v-progress-linear v-else-if="!status" indeterminate aria-label="读取导入状态" />
      <FolderImportProgress
        v-if="status && status.state !== 'idle'"
        :status="status" :page="page" :retrying="action === 'retry'" :busy="busy"
        @page="refresh" @retry="submit('retry')" />
      <v-card-text v-else-if="status" class="text-medium-emphasis">
        按文件名顺序扫描子目录，已入库的相同内容将跳过。
      </v-card-text>
    </v-card>
  </v-col>
  <ServerFilePicker
    v-model="showFilePicker" :initial-path="selectedPath"
    @select="selectedPath = $event" />
</template>
