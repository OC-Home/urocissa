<script setup lang="ts">
import { computed } from 'vue'
import { useDisplay } from 'vuetify'
import { useUploadStore } from '@/store/uploadStore'
import { useConfigStore } from '@/store/configStore'
import { useModalStore } from '@/store/modalStore'
import { createEmptyAlbum } from '@utils/createAlbums'
import { navigateToAlbum } from '@/route/navigator'
import { useRouter } from 'vue-router'

const router = useRouter()
const { smAndDown } = useDisplay()
const uploadStore = useUploadStore('mainId')
const config = useConfigStore('mainId')
const modal = useModalStore('mainId')
const showUploadProgress = computed(
  () => uploadStore.currentRunTotalCount > 0 && uploadStore.hasActiveWork
)
const showCompletedUploadError = computed(
  () => uploadStore.currentRunIsComplete && uploadStore.currentRunErrorCount > 0
)
const uploadProgress = computed(() => {
  const percent = uploadStore.currentRunProgressPercent
  return uploadStore.hasActiveWork && percent >= 100 ? 99 : percent
})
const uploadProgressColor = computed(() =>
  uploadStore.currentRunErrorCount > 0 ? 'error' : 'primary'
)

async function createAlbum() {
  const id = await createEmptyAlbum()
  if (typeof id === 'string') await navigateToAlbum(id, router)
}
</script>

<template>
  <v-btn
    v-if="showUploadProgress || showCompletedUploadError" :to="{name:'upload'}"
    icon aria-label="查看上传进度" class="ms-2">
    <v-progress-circular :model-value="showUploadProgress ? uploadProgress : 100" :color="uploadProgressColor" size="36" width="3">
      <v-icon :icon="showCompletedUploadError ? 'mdi-alert' : 'mdi-upload'" size="18" />
    </v-progress-circular>
  </v-btn>
  <v-menu v-else-if="!config.config?.readOnlyMode">
    <template #activator="{ props }">
      <v-btn
        v-bind="props" color="primary" variant="flat" rounded="lg"
        class="ms-2 ms-md-8 px-3 px-md-5" :height="smAndDown ? 36 : 44"
        prepend-icon="mdi-plus" :append-icon="smAndDown ? undefined : 'mdi-chevron-down'"
        data-testid="navbar-upload-btn">添加照片</v-btn>
    </template>
    <v-list slim rounded="lg">
      <v-list-item prepend-icon="mdi-cloud-upload-outline" title="上传照片和视频" :to="{ name: 'upload' }" />
      <v-list-item prepend-icon="mdi-folder-open-outline" title="导入服务器文件夹" @click="modal.showFolderImport = true" />
      <v-divider class="my-1" />
      <v-list-item prepend-icon="mdi-folder-plus-outline" title="新建相册" @click="createAlbum" />
    </v-list>
  </v-menu>
</template>
