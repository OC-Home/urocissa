<script setup lang="ts">
import { computed, onMounted, shallowRef } from 'vue'
import { startLocationJob } from '@/api/location'
import { useReindexJobs } from '@/script/hook/useReindexJobs'
import { tryWithMessageStore } from '@/script/utils/try_catch'
import { useMessageStore } from '@/store/messageStore'
import ReindexJobItem from '@/components/Modal/Reindex/ReindexJobItem.vue'
import LocationJobPreview from './LocationJobPreview.vue'

defineProps<{ readOnly: boolean; installedCount: number }>()

const messages = useMessageStore('mainId')
const { jobs, activeJobs, lastError, cancelingJobIds, refreshJobs, startPolling, cancel } = useReindexJobs()
const selectedJob = shallowRef<string>()
const submitting = shallowRef(false)
const radius = shallowRef(250)
const radiusOptions = [
  { title: '仅按行政区分组', value: 0 },
  { title: '100 米', value: 100 },
  { title: '250 米', value: 250 },
  { title: '500 米', value: 500 },
  { title: '1 公里', value: 1000 }
]
const locationJobs = computed(() => jobs.value.filter(job => job.locationJob === true))
const busy = computed(() => submitting.value || activeJobs.value.some(job => job.locationJob === true))

async function refresh() {
  await tryWithMessageStore('mainId', refreshJobs)
}

async function submit() {
  if (busy.value) return
  submitting.value = true
  try {
    const accepted = await tryWithMessageStore('mainId', () => startLocationJob(radius.value))
    if (!accepted) return
    selectedJob.value = undefined
    messages.success(`已将 ${accepted.targetCount.toLocaleString('zh-CN')} 项媒体加入地点任务队列。`)
    startPolling()
    await refresh()
  } finally {
    submitting.value = false
  }
}

function cancelJob(jobId: string) {
  void tryWithMessageStore('mainId', () => cancel(jobId))
}

onMounted(() => { void refresh() })
</script>

<template>
  <v-card flat border rounded="lg">
    <v-card-item
      title="媒体地点任务"
      subtitle="读取图库中的照片和视频，在已下载区域内生成地点分组"
    />
    <v-divider />
    <v-card-text>
      <v-alert
        v-if="installedCount === 0"
        type="info"
        variant="tonal"
        density="compact"
        class="mb-4"
        text="下载至少一个地区的边界后，即可开始。"
      />
      <v-sheet color="transparent" class="d-flex flex-wrap align-center ga-3">
        <v-select
          v-model="radius"
          :items="radiusOptions"
          label="同一行政区内的聚类距离"
          variant="outlined"
          density="comfortable"
          class="flex-grow-1"
          hide-details
          :disabled="readOnly || busy"
        />
        <v-btn
          text="开始定位"
          prepend-icon="mdi-map-marker-radius-outline"
          color="primary"
          variant="flat"
          :disabled="readOnly || installedCount === 0 || busy"
          :loading="submitting"
          @click="submit"
        />
      </v-sheet>
    </v-card-text>
    <v-divider />
    <v-card-text>
      <v-alert v-if="lastError" type="error" variant="tonal" title="获取任务失败">
        <template #append>
          <v-btn variant="text" text="重试" @click="refresh" />
        </template>
      </v-alert>
      <v-empty-state
        v-else-if="locationJobs.length === 0"
        icon="mdi-map-marker-off-outline"
        title="暂无地点任务"
      />
      <template v-for="job in locationJobs" :key="job.jobId">
        <ReindexJobItem
          :job="job"
          :canceling="cancelingJobIds.has(job.jobId)"
          :read-only="readOnly"
          @cancel="cancelJob"
        />
        <v-btn
          v-if="job.state === 'completed' || job.state === 'completedWithErrors'"
          :text="selectedJob === job.jobId ? '收起分组' : '查看分组'"
          prepend-icon="mdi-map-marker-multiple-outline"
          variant="tonal"
          class="mb-4"
          @click="selectedJob = selectedJob === job.jobId ? undefined : job.jobId"
        />
        <LocationJobPreview
          v-if="selectedJob === job.jobId"
          :job-id="job.jobId"
          :read-only="readOnly"
        />
      </template>
    </v-card-text>
  </v-card>
</template>
