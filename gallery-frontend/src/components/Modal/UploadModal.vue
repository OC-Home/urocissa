<script setup lang="ts">
import { computed, onMounted, onUnmounted } from 'vue'
import { useRouter } from 'vue-router'
import humanizeDuration from 'humanize-duration'
import { handlePriorityEscape } from '@/script/utils/priorityEscape'
import { useModalStore } from '@/store/modalStore'
import { useUploadStore } from '@/store/uploadStore'

const router = useRouter()
const uploadStore = useUploadStore('mainId')
const modalStore = useModalStore('mainId')

const title = computed(() => {
  if (uploadStore.hasActiveWork) {
    return `正在上传第 ${uploadStore.currentRunCompletedCount + 1} / ${uploadStore.currentRunTotalCount} 个文件`
  }
  if (uploadStore.currentRunErrorCount > 0) return '上传结束，部分文件未能上传'
  return '上传完成'
})

const subtitle = computed(() => {
  const currentName = uploadStore.currentItem?.file.name
  if (currentName !== undefined) return currentName
  return `成功 ${uploadStore.currentRunSuccessCount} 个 · 异常 ${uploadStore.currentRunErrorCount} 个`
})

const remainingLabel = computed(() => {
  if (!uploadStore.hasActiveWork || uploadStore.remainingTime <= 0) return undefined
  return `预计剩余 ${humanizeDuration(uploadStore.remainingTime * 1000, {
    language: 'zh_CN',
    units: ['h', 'm', 's'],
    largest: 1,
    round: true
  })}`
})

const statusIcon = computed(() => {
  if (uploadStore.hasActiveWork) return 'mdi-cloud-upload'
  if (uploadStore.currentRunErrorCount > 0) return 'mdi-alert-circle'
  return 'mdi-cloud-check-variant'
})

const statusColor = computed(() => {
  if (uploadStore.currentRunErrorCount > 0) return 'error'
  return uploadStore.hasActiveWork ? 'primary' : 'success'
})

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
        :model-value="uploadStore.currentRunProgressPercent"
        :color="statusColor"
        size="48"
        width="4"
        class="ma-4"
      >
        <v-icon :icon="statusIcon" />
      </v-progress-circular>
    </template>

    <v-card-text v-if="remainingLabel" class="pt-0 text-caption text-medium-emphasis">
      {{ remainingLabel }}
    </v-card-text>

    <v-card-actions class="justify-end px-4 pb-4">
      <v-btn variant="text" prepend-icon="mdi-format-list-bulleted" @click="showDetails">
        查看详情
      </v-btn>
      <v-btn
        v-if="uploadStore.hasActiveWork"
        variant="outlined"
        color="warning"
        @click="uploadStore.cancelAll"
      >
        全部取消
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
