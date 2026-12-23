<template>
  <HomeBarTemplate isolation-id="tempId">
    <template #content>
      <v-toolbar class="bg-surface"
        ><v-btn icon="mdi-close" @click="modalStore.showHomeTempModal = false"></v-btn>
        <v-card
          variant="flat"
          class="w-100"
          :title="`将 ${collectionStore.selectedCount(prefetchStore.dataLength)} 项添加到「${album.title?.trim() || '未命名相册'}」`"
        >
        </v-card>
        <v-spacer></v-spacer>
        <SelectInverse isolation-id="tempId" />
        <SelectAll
          isolation-id="tempId"
          v-if="
            prefetchStore.dataLength === 0 ||
            prefetchStore.dataLength !== collectionStore.selectedCount(prefetchStore.dataLength)
          "
        />
        <SelectClear v-else isolation-id="tempId" />
        <v-btn
          :loading="waiting"
          :disabled="!collectionStore.hasSelection(prefetchStore.dataLength)"
          color="teal-accent-4"
          variant="flat"
          class="ma-2 button button-submit"
          @click="submit"
        >
          添加
        </v-btn>
      </v-toolbar>
    </template>
  </HomeBarTemplate>
</template>
<script setup lang="ts">
import { useCollectionStore } from '@/store/collectionStore'
import { usePrefetchStore } from '@/store/prefetchStore'
import SelectAll from '@Menu/MenuButton/BtnSelectAll.vue'
import SelectClear from '@Menu/MenuButton/BtnSelectClear.vue'
import SelectInverse from '@Menu/MenuButton/BtnSelectInverse.vue'
import HomeBarTemplate from '@/components/NavBar/HomeBars/HomeBarTemplate.vue'
import { GalleryAlbum } from '@type/types'
import { useModalStore } from '@/store/modalStore'
import { ref, watchEffect } from 'vue'
import { editAlbums } from '@/api/editAlbums'
import { refreshAlbumMetadata } from '@utils/refreshAlbumMetadata'
import { useRoute } from 'vue-router'

const props = defineProps<{
  album: GalleryAlbum
}>()
const collectionStore = useCollectionStore('tempId')
const prefetchStore = usePrefetchStore('tempId')
const modalStore = useModalStore('mainId')
const route = useRoute()

const waiting = ref(false)

const submit = async () => {
  waiting.value = true
  try {
    const saved = await editAlbums(collectionStore.descriptor(), [props.album.id], [], 'tempId')
    if (!saved) return
    modalStore.showHomeTempModal = false
    const albumId = route.params.hash
    if (typeof albumId === 'string') await refreshAlbumMetadata(albumId)
  } finally {
    waiting.value = false
  }
}
watchEffect(() => {
  // persist to edit mode
  if (!collectionStore.editModeOn) {
    collectionStore.editModeOn = true
  }
})
</script>
