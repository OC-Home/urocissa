<script setup lang="ts">
import { computed, shallowRef } from 'vue'
import type { AlbumInfo } from '@type/types'
import {
  useUploadStore,
  type UploadPresentationOptions,
  type UploadTarget
} from '@/store/uploadStore'
import { useConfigStore } from '@/store/configStore'
import UploadControls from './UploadControls.vue'
import UploadQueueTable from './UploadQueueTable.vue'

const emit = defineEmits<{
  showFormats: []
}>()

const presignedAlbumIds = defineModel<string[]>('presignedAlbumIds', { required: true })
const presignedTags = defineModel<string[]>('presignedTags', { required: true })
const props = defineProps<{
  albums: readonly AlbumInfo[]
  tagSuggestions: readonly string[]
}>()

const uploadStore = useUploadStore('mainId')
const configStore = useConfigStore('mainId')
const currentTab = shallowRef<'uploading' | 'success' | 'issues'>('uploading')
const silentSummary: UploadPresentationOptions = { showSummaryPanel: false }

const emptyStateTitle = computed(() =>
  configStore.isMobile ? '选择照片和视频' : '将照片和视频拖到这里'
)
const emptyStateDescription = computed(() =>
  configStore.isMobile
    ? '选择文件后将自动开始上传。'
    : '也可以粘贴剪贴板里的图片，或点击「选择文件」开始上传。'
)

const tabs = computed(() => [
  {
    value: 'uploading' as const,
    label: '上传中',
    icon: 'mdi-upload',
    count: uploadStore.uploadingItems.length
  },
  {
    value: 'success' as const,
    label: '已完成',
    icon: 'mdi-check-circle',
    count: uploadStore.successItems.length
  },
  {
    value: 'issues' as const,
    label: '失败',
    icon: 'mdi-alert-circle',
    count: uploadStore.issueItems.length
  }
])

const selectedTarget = computed<UploadTarget | undefined>(() => {
  const albums = presignedAlbumIds.value.flatMap((albumId) => {
    const album = props.albums.find((candidate) => candidate.albumId === albumId)
    return album === undefined ? [] : [{ id: album.albumId, name: album.displayName }]
  })
  const tags = [
    ...new Set(presignedTags.value.map((tag) => tag.trim()).filter((tag) => tag !== ''))
  ]
  if (albums.length === 0 && tags.length === 0) return undefined
  return { albums, tags }
})

function addFiles(): void {
  uploadStore.openFilePicker(selectedTarget.value, silentSummary)
}

function retryItem(itemId: string): void {
  uploadStore.retryItem(itemId, silentSummary)
}

function retryAll(): void {
  uploadStore.retryAll(silentSummary)
}
</script>

<template>
  <v-sheet class="min-h-0 d-flex flex-column h-100">
    <UploadControls
      v-model:presigned-album-ids="presignedAlbumIds"
      v-model:presigned-tags="presignedTags"
      :albums="albums"
      :tag-suggestions="tagSuggestions"
      :has-active-work="uploadStore.hasActiveWork"
      @add-files="addFiles"
      @cancel-all="uploadStore.cancelAll"
      @show-formats="emit('showFormats')"
    />

    <v-tabs
      v-model="currentTab"
      color="primary"
      density="comfortable"
      grow
      show-arrows
      class="border-b flex-shrink-0 flex-grow-0"
    >
      <v-tab
        v-for="tab in tabs"
        :key="tab.value"
        :value="tab.value"
        :aria-label="tab.label"
        class="text-none"
      >
        <v-icon class="d-none d-sm-flex" :icon="tab.icon" />
        <v-sheet color="transparent" class="ms-1">{{ tab.label }}</v-sheet>
        <v-chip size="x-small" class="ml-2" variant="tonal">{{ tab.count }}</v-chip>
      </v-tab>
    </v-tabs>

    <v-tabs-window v-model="currentTab" class="upload-tab-window flex-1-1-0 min-h-0 overflow-hidden">
      <v-tabs-window-item value="uploading" class="upload-tab-item">
        <v-sheet class="d-flex flex-column h-100 min-h-0">
          <v-empty-state
            v-if="uploadStore.uploadingItems.length === 0"
            icon="mdi-cloud-upload-outline"
            size="72"
            class="min-h-0 ma-auto overflow-y-auto pa-4"
            :title="emptyStateTitle"
            :text="emptyStateDescription"
          >
            <template #actions>
              <v-btn color="primary" variant="flat" rounded="lg" prepend-icon="mdi-plus" @click="addFiles">
                选择文件
              </v-btn>
            </template>
          </v-empty-state>
          <UploadQueueTable
            v-else
            :items="uploadStore.uploadingItems"
            mode="uploading"
            @cancel="uploadStore.cancelItem"
            @retry="retryItem"
            @clear="uploadStore.clearItem"
          />
        </v-sheet>
      </v-tabs-window-item>

      <v-tabs-window-item value="success" class="upload-tab-item">
        <v-sheet class="d-flex flex-column h-100 min-h-0">
          <v-sheet class="d-flex align-center justify-end px-4 py-2 border-b flex-grow-0">
            <v-btn
              variant="text"
              prepend-icon="mdi-notification-clear-all"
              :disabled="uploadStore.successItems.length === 0"
              @click="uploadStore.clearCompleted"
            >
              清空已完成
            </v-btn>
          </v-sheet>
          <v-empty-state
            v-if="uploadStore.successItems.length === 0"
            class="min-h-0 ma-auto overflow-y-auto pa-4"
            icon="mdi-check-circle-outline"
            size="64"
            text="上传完成的文件会显示在这里。"
          />
          <UploadQueueTable
            v-else
            :items="uploadStore.successItems"
            mode="success"
            @cancel="uploadStore.cancelItem"
            @retry="retryItem"
            @clear="uploadStore.clearItem"
          />
        </v-sheet>
      </v-tabs-window-item>

      <v-tabs-window-item value="issues" class="upload-tab-item">
        <v-sheet class="d-flex flex-column h-100 min-h-0">
          <v-sheet class="d-flex align-center flex-wrap ga-2 px-4 py-2 border-b flex-grow-0">
            <v-btn
              variant="text"
              color="primary"
              prepend-icon="mdi-refresh"
              :disabled="uploadStore.issueItems.length === 0"
              @click="retryAll"
            >
              全部重试
            </v-btn>
            <v-spacer />
            <v-btn
              variant="text"
              prepend-icon="mdi-notification-clear-all"
              :disabled="uploadStore.issueItems.length === 0"
              @click="uploadStore.clearIssues"
            >
              清空失败记录
            </v-btn>
          </v-sheet>
          <v-empty-state
            v-if="uploadStore.issueItems.length === 0"
            class="min-h-0 ma-auto overflow-y-auto pa-4"
            icon="mdi-check-decagram-outline"
            size="64"
            text="没有上传失败的文件。"
          />
          <UploadQueueTable
            v-else
            :items="uploadStore.issueItems"
            mode="issues"
            @cancel="uploadStore.cancelItem"
            @retry="retryItem"
            @clear="uploadStore.clearItem"
          />
        </v-sheet>
      </v-tabs-window-item>
    </v-tabs-window>
  </v-sheet>
</template>

<style scoped>
.upload-tab-window :deep(.v-window__container),
.upload-tab-window :deep(.v-window-item) {
  height: 100%;
  min-height: 0;
}
</style>
