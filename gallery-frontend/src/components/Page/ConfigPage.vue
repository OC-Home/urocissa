<script setup lang="ts">
import { cloneDeep } from 'lodash'
import { computed, ref, onMounted, onBeforeUnmount, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useConfigStore } from '@/store/configStore'
import { useInitializedStore } from '@/store/initializedStore'
import type { AppConfig } from '@/api/config'
import PageTemplate from './PageLayout/PageTemplate.vue'
import DisplaySettings from './Config/DisplaySettings.vue'
import StorageAndSync from './Config/StorageAndSync.vue'
import FolderImport from './Config/FolderImport.vue'
import AdvancedConfig from './Config/AdvancedConfig.vue'
import ResourceManagement from './Config/ResourceManagement.vue'
import LocationCache from './Config/LocationCache.vue'

const route = useRoute()
const router = useRouter()
const configStore = useConfigStore('mainId')
const initializedStore = useInitializedStore('mainId')
const tab = computed(() => {
  if (route.query.tab === 'server' || route.query.tab === 'resources' || route.query.tab === 'cache') return route.query.tab
  return 'display'
})
const server = computed(() => tab.value === 'server')
function setTab(value: unknown) {
  const query = value === 'server' || value === 'resources' || value === 'cache' ? { tab: value } : {}
  void router.replace({ name: 'config', query })
}

const loading = ref(false)
const localSettings = ref<AppConfig>()

async function loadServerSettings() {
  if (loading.value || localSettings.value) return
  loading.value = true
  try {
    await configStore.fetchConfig()
    if (configStore.config) localSettings.value = cloneDeep(configStore.config)
  } finally {
    loading.value = false
  }
}

watch(server, active => {
  if (active) void loadServerSettings()
}, { immediate: true })

onMounted(() => { initializedStore.initialized = true })
onBeforeUnmount(() => { initializedStore.initialized = false })
</script>

<template>
  <PageTemplate preset="card" width="full">
    <template #content>
      <v-tabs
        :model-value="tab"
        color="primary"
        class="border-b mb-4"
        @update:model-value="setTab"
      >
        <v-tab value="display" prepend-icon="mdi-palette-outline">显示设置</v-tab>
        <v-tab value="server" prepend-icon="mdi-server-outline">服务器配置</v-tab>
        <v-tab value="resources" prepend-icon="mdi-package-variant-closed">资源管理</v-tab>
        <v-tab value="cache" prepend-icon="mdi-database-outline">下载缓存</v-tab>
      </v-tabs>
      <DisplaySettings v-show="tab === 'display'" />
      <ResourceManagement v-if="tab === 'resources'" />
      <LocationCache v-if="tab === 'cache'" />
      <v-sheet v-show="server">
        <v-progress-linear v-if="loading" color="primary" indeterminate aria-label="正在加载服务器配置" />
        <v-row v-else-if="localSettings" density="comfortable">
          <v-col cols="12" lg="6">
            <v-row density="comfortable">
              <v-col cols="12">
                <v-list border rounded="lg">
                  <v-list-item to="/account" title="我的账号" subtitle="修改个人资料和登录密码" prepend-icon="mdi-account-circle-outline" append-icon="mdi-chevron-right" />
                </v-list>
              </v-col>
              <StorageAndSync v-model:sync-paths="localSettings.syncPaths" />
            </v-row>
          </v-col>
          <v-col cols="12" lg="6">
            <v-row density="comfortable">
              <FolderImport />
              <AdvancedConfig
                v-model:auth-key="localSettings.authKey"
                v-model:has-auth-key="localSettings.hasAuthKey"
                v-model:discord-hook-url="localSettings.discordHookUrl"
                v-model:read-only-mode="localSettings.readOnlyMode"
                v-model:disable-img="localSettings.disableImg"
                v-model:has-discord-hook="localSettings.hasDiscordHook"
                v-model:write-behind="localSettings.writeBehind"
              />
            </v-row>
          </v-col>
        </v-row>
        <v-alert v-else type="error" variant="tonal" title="服务器配置加载失败">
          <template #append>
            <v-btn variant="text" @click="loadServerSettings">重试</v-btn>
          </template>
        </v-alert>
      </v-sheet>
    </template>
  </PageTemplate>
</template>
