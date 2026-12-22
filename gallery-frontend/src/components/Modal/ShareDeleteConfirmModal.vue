<script setup lang="ts">
import { ref } from 'vue'
import BaseModal from './BaseModal.vue'
import axios from 'axios'
import { useModalStore } from '@/store/modalStore'
import { useAlbumStore } from '@/store/albumStore'
import { useMessageStore } from '@/store/messageStore'
import type { EditShareData } from '@/type/types'
import { tryWithMessageStore } from '@/script/utils/try_catch'

const props = defineProps<{ deleteShareData: EditShareData }>()

const modalStore = useModalStore('mainId')
const albumStore = useAlbumStore('mainId')
const messageStore = useMessageStore('mainId')

const loading = ref(false)

async function submit() {
  if (loading.value) return
  loading.value = true
  try {
    await tryWithMessageStore('mainId', async () => {
      await axios.put('/put/delete_share', {
        albumId: props.deleteShareData.albumId,
        shareId: props.deleteShareData.share.url
      })
      messageStore.success('分享链接已删除')
      modalStore.showDeleteShareModal = false
      await albumStore.refreshAlbums()
    })
  } finally {
    loading.value = false
  }
}
</script>

<template>
  <BaseModal
    id="delete-share-modal"
    v-model="modalStore.showDeleteShareModal"
    title="删除分享链接"
    :loading="loading"
  >
    <v-alert type="warning" variant="tonal" class="text-break">
      删除后，其他人将无法再通过此链接访问「{{ deleteShareData.displayName }}」。此操作无法撤销。
    </v-alert>
    <v-sheet class="mt-3 text-body-small text-medium-emphasis text-break">
      {{ deleteShareData.share.description || deleteShareData.share.url }}
    </v-sheet>
    <template #actions>
      <v-spacer />
      <v-btn :disabled="loading" @click="modalStore.showDeleteShareModal = false">取消</v-btn>
      <v-btn color="error" variant="flat" :loading="loading" @click="submit">删除链接</v-btn>
    </template>
  </BaseModal>
</template>
