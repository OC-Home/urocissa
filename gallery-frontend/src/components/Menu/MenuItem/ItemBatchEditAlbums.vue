<template>
  <v-list-item prepend-icon="mdi-image-album" @click="showBatchEditAlbumsModal">
    <v-list-item-title class="wrap">批量编辑相册</v-list-item-title>
  </v-list-item>
</template>

<script lang="ts" setup>
import { useModalStore } from '@/store/modalStore'
const modalStore = useModalStore('mainId')

const showBatchEditAlbumsModal = () => {
  modalStore.showBatchEditAlbumsModal = true
}
</script>
