<script setup lang="ts">
import { computed, onMounted, shallowRef, watch } from 'vue'
import type { AlbumInfo } from '@type/types'
import { useUploadStore, type UploadTarget } from '@/store/uploadStore'
import { useConfigStore } from '@/store/configStore'
import UploadControls from './UploadControls.vue'
import UploadTaskItem from './UploadTaskItem.vue'

const props = defineProps<{
  albums: readonly AlbumInfo[]
  tagSuggestions: readonly string[]
}>()

const emit = defineEmits<{ showFormats: [] }>()
const presignedAlbumIds = defineModel<string[]>('presignedAlbumIds', { required: true })
const presignedTags = defineModel<string[]>('presignedTags', { required: true })
const uploadStore = useUploadStore('mainId')
const configStore = useConfigStore('mainId')
const expanded = shallowRef<string>()
const page = shallowRef(1)
const pageSize = 8
const readOnly = computed(() => configStore.config?.readOnlyMode === true)
const pageCount = computed(() => Math.ceil(uploadStore.orderedTasks.length / pageSize))
const visibleTasks = computed(() =>
  uploadStore.orderedTasks.slice((page.value - 1) * pageSize, page.value * pageSize)
)
const emptyDescription = computed(() => configStore.isMobile
  ? '可以一次选择多张照片和视频。'
  : '可以选择多张照片和视频，也可以拖入文件或粘贴图片。'
)

const selectedTarget = computed<UploadTarget | undefined>(() => {
  const albums = presignedAlbumIds.value.flatMap((albumId) => {
    const album = props.albums.find(candidate => candidate.albumId === albumId)
    return album === undefined ? [] : [{ id: album.albumId, name: album.displayName }]
  })
  const tags = [...new Set(presignedTags.value.map(tag => tag.trim()).filter(Boolean))]
  return albums.length === 0 && tags.length === 0 ? undefined : { albums, tags }
})

function addFiles() {
  uploadStore.openFilePicker(selectedTarget.value, { showSummaryPanel: false })
}

function toggleDetails(id: string) {
  if (expanded.value === id) {
    expanded.value = undefined
  } else {
    expanded.value = id
    void uploadStore.loadDetails(id)
  }
}

watch(() => uploadStore.orderedTasks[0]?.id, () => { page.value = 1 })
watch(() => uploadStore.accountId, () => {
  expanded.value = undefined
  void uploadStore.loadQueue()
})
onMounted(() => { void uploadStore.loadQueue() })
</script>

<template>
  <v-sheet class="h-100 min-h-0 overflow-y-auto">
    <UploadControls
      v-model:presigned-album-ids="presignedAlbumIds"
      v-model:presigned-tags="presignedTags"
      :albums="albums"
      :tag-suggestions="tagSuggestions"
      :concurrency="uploadStore.concurrency"
      :saving-concurrency="uploadStore.savingConcurrency"
      :can-configure="uploadStore.accountId !== undefined"
      :creating="uploadStore.creating > 0"
      :read-only="readOnly"
      @add-files="addFiles"
      @change-concurrency="uploadStore.changeConcurrency"
      @show-formats="emit('showFormats')"
    />

    <v-sheet class="pa-4">
      <v-alert v-if="uploadStore.queueError" type="error" variant="tonal" class="mb-4">
        {{ uploadStore.queueError }}
        <v-btn class="ms-2" variant="text" text="刷新任务" @click="uploadStore.loadQueue" />
      </v-alert>

      <v-progress-linear
        v-if="uploadStore.loading || uploadStore.creating > 0"
        indeterminate
        color="primary"
        :aria-label="uploadStore.creating > 0 ? '正在整理所选文件' : '正在读取上传任务'"
      />
      <v-empty-state
        v-if="uploadStore.orderedTasks.length === 0 && !uploadStore.loading && !uploadStore.queueError"
        icon="mdi-cloud-upload-outline"
        :title="uploadStore.creating > 0 ? '正在整理所选文件' : '暂无上传任务'"
        :text="uploadStore.creating > 0 ? undefined : emptyDescription"
      />

      <UploadTaskItem
        v-for="task in visibleTasks"
        :key="task.id"
        :task="task"
        :expanded="expanded === task.id"
        :read-only="readOnly"
        @toggle-details="toggleDetails(task.id)"
      />

      <v-pagination
        v-if="pageCount > 1"
        v-model="page"
        :length="pageCount"
        :total-visible="3"
        density="compact"
        aria-label="上传任务分页"
      />
    </v-sheet>
  </v-sheet>
</template>
