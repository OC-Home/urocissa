<script setup lang="ts">
import { computed, onMounted, shallowRef } from 'vue'
import { useConfigStore } from '@/store/configStore'
import LocationResourceList from './LocationResourceList.vue'
import LocationJobs from './LocationJobs.vue'

const config = useConfigStore('mainId')
const installedCount = shallowRef(0)
const readOnly = computed(() => config.config?.readOnlyMode ?? false)

onMounted(() => { void config.fetchConfig() })
</script>

<template>
  <v-alert
    v-if="readOnly"
    class="mb-4"
    type="info"
    variant="tonal"
    text="服务器处于只读模式，可查看已下载的资源和任务。"
  />
  <v-row density="comfortable">
    <v-col cols="12" lg="5">
      <LocationResourceList :read-only="readOnly" @installed="installedCount = $event" />
    </v-col>
    <v-col cols="12" lg="7">
      <LocationJobs :read-only="readOnly" :installed-count="installedCount" />
    </v-col>
  </v-row>
</template>
