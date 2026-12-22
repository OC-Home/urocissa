<template>
  <v-btn icon="mdi-close" aria-label="退出选择模式" @click="collectionStore.leaveEdit"></v-btn>
</template>

<script lang="ts" setup>
import { useCollectionStore } from '@/store/collectionStore'
import { useRoute } from 'vue-router'
import { getIsolationIdByRoute } from '@utils/getter'
const route = useRoute()
const isolationId = getIsolationIdByRoute(route)

const collectionStore = useCollectionStore(isolationId)
</script>
