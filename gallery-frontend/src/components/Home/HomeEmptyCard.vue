<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useCollectionStore } from '@/store/collectionStore'
import { useConfigStore } from '@/store/configStore'
import { useModalStore } from '@/store/modalStore'
import { createEmptyAlbum } from '@utils/createAlbums'
import { navigateToAlbum } from '@/route/navigator'
import type { IsolationId } from '@type/types'

const props = defineProps<{ isolationId: IsolationId }>()
const route = useRoute()
const router = useRouter()
const collection = useCollectionStore(props.isolationId)
const config = useConfigStore('mainId')
const modal = useModalStore('mainId')
const canWrite = computed(() => route.meta.baseName !== 'share' && config.config?.readOnlyMode !== true)
const albumId = computed(() => route.meta.level === 3 && typeof route.params.hash === 'string' ? route.params.hash : undefined)

const empty = computed(() => {
  const search = route.query[props.isolationId === 'subId' ? 'subSearch' : 'search']
  if (String(search ?? '').trim()) {
    return { icon: 'mdi-magnify', title: '没有找到匹配的项目', text: '试试其他关键词，或调整筛选条件。' }
  }
  if (route.meta.baseName === 'share') return { icon: 'mdi-image-outline', title: '暂无分享内容' }
  if (albumId.value !== undefined) {
    return collection.editModeOn
      ? { icon: 'mdi-check-circle-outline', title: '所有照片都已添加' }
      : { icon: 'mdi-image-album', title: '相册里还没有照片', action: 'album' }
  }
  switch (route.meta.baseName) {
    case 'albums':
      return { icon: 'mdi-folder-plus-outline', title: '还没有相册', action: 'create' }
    case 'favorite':
      return { icon: 'mdi-heart-outline', title: '还没有收藏', text: '收藏的照片和视频会显示在这里。' }
    case 'archived':
      return { icon: 'mdi-archive-outline', title: '还没有归档项目', text: '归档的照片将不再显示在首页。' }
    case 'trashed':
      return { icon: 'mdi-trash-can-outline', title: '回收站是空的' }
    case 'videos':
      return { icon: 'mdi-play-box-outline', title: '还没有视频', action: 'upload' }
    default:
      return { icon: 'mdi-image-multiple-outline', title: '图库还是空的', action: 'upload',
        text: canWrite.value ? '上传照片和视频，或从服务器导入已有的照片。' : undefined }
  }
})

async function createAlbum() {
  const id = await createEmptyAlbum()
  if (typeof id === 'string') await navigateToAlbum(id, router)
}
</script>

<template>
  <v-empty-state class="ma-auto px-3" :title="empty.title" :text="empty.text">
    <template #media>
      <v-sheet color="surface-light" rounded="circle" width="96" height="96" class="pa-6 mb-4 mx-auto">
        <v-icon :icon="empty.icon" color="primary" size="48" />
      </v-sheet>
    </template>
    <template v-if="canWrite && empty.action" #actions>
      <v-sheet class="d-flex flex-wrap ga-2 justify-center">
        <v-btn v-if="empty.action === 'create'" rounded="lg" color="primary" prepend-icon="mdi-plus" @click="createAlbum">新建相册</v-btn>
        <template v-else>
          <v-btn
            color="primary" variant="flat" rounded="lg" prepend-icon="mdi-cloud-upload-outline"
            :to="{ name: 'upload', query: { albumId } }">上传文件</v-btn>
          <v-btn v-if="empty.action === 'album'" variant="tonal" rounded="lg" @click="modal.showHomeTempModal = true">从图库选择</v-btn>
          <v-btn
            v-else variant="tonal" rounded="lg" color="primary" prepend-icon="mdi-folder-outline"
            @click="modal.showFolderImport = true">导入文件夹</v-btn>
        </template>
      </v-sheet>
    </template>
  </v-empty-state>
</template>
