<script setup lang="ts">
import { IsolationId } from '@type/types'
import { usePrefetchStore } from '@/store/prefetchStore'
import { useInitializedStore } from '@/store/initializedStore'

const props = defineProps<{
  isolationId: IsolationId
}>()

const prefetchStore = usePrefetchStore(props.isolationId)
const initializedStore = useInitializedStore(props.isolationId)
</script>

<template>
  <v-toolbar flat height="2" class="no-select bg-surface">
    <v-progress-linear
      id="progress-bar"
      class="bg-surface"
      v-if="prefetchStore.refreshing || (!initializedStore.initialized && !prefetchStore.loadFailed)"
      indeterminate
      color="primary"
      height="2"
      :style="{
        border: 0
      }"
    >
    </v-progress-linear>
  </v-toolbar>
</template>
