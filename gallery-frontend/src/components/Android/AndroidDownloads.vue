<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from 'vue'
import { useRoute } from 'vue-router'
import { session } from '@/store/session'
import GalleryBrand from '@/components/Page/PageLayout/GalleryBrand.vue'
import {
  androidApkUrl,
  androidReleaseSummary,
  readAndroidReleases,
  type AndroidRelease
} from '@/api/androidReleases'

const route = useRoute()
const releases = shallowRef<AndroidRelease[]>([])
const loading = ref(true)
const failed = ref(false)
const latest = computed(() => releases.value[0])
const versionCode = computed(() => typeof route.params.code === 'string' ? Number(route.params.code) : null)
const selected = computed(() => versionCode.value === null
  ? latest.value
  : releases.value.find(release => release.versionCode === versionCode.value))

async function load() {
  loading.value = true
  failed.value = false
  try {
    releases.value = await readAndroidReleases()
  } catch {
    failed.value = true
  } finally {
    loading.value = false
  }
}

onMounted(load)
</script>

<template>
  <v-container max-width="880" class="px-4 px-sm-6 py-6 py-sm-12">
    <v-sheet color="transparent" class="d-flex flex-wrap align-center justify-space-between ga-2 mb-6">
      <GalleryBrand />
      <v-btn :to="session ? '/home' : '/login'" variant="text">
        {{ session ? '进入图库' : '管理员登录' }}
      </v-btn>
    </v-sheet>

    <v-sheet color="transparent" class="d-flex flex-wrap align-center justify-space-between ga-2 mb-4">
      <v-sheet tag="h1" color="transparent" class="text-headline-medium">Android 下载</v-sheet>
      <v-btn to="/certificates" prepend-icon="mdi-certificate-outline" variant="text">HTTPS 证书</v-btn>
    </v-sheet>
    <v-progress-linear v-if="loading" indeterminate color="primary" aria-label="加载版本" />
    <v-alert v-else-if="failed" type="error" variant="tonal" title="暂时无法加载 APK 版本">
      <template #append>
        <v-btn variant="text" @click="load">重试</v-btn>
      </template>
    </v-alert>
    <v-empty-state
      v-else-if="releases.length === 0"
      icon="mdi-android"
      title="暂无可下载的 Android 版本"
      text="管理员开启公开下载后，APK 会显示在这里。"
    >
      <template v-if="session" #actions>
        <v-btn to="/account/android-releases" variant="tonal">管理 Android 版本</v-btn>
      </template>
    </v-empty-state>
    <template v-else>
      <v-card v-if="selected" variant="flat" border rounded="lg" class="mb-6">
        <v-card-item prepend-icon="mdi-android">
          <v-card-title class="text-wrap">
            {{ versionCode === null ? '最新版本' : '版本详情' }} · {{ selected.versionName }}
          </v-card-title>
          <v-card-subtitle>{{ androidReleaseSummary(selected) }}</v-card-subtitle>
        </v-card-item>
        <v-card-text v-if="selected.notes" class="text-pre-wrap text-break">{{ selected.notes }}</v-card-text>
        <v-card-actions class="flex-wrap ga-2 px-4 pb-4">
          <v-btn
            :href="androidApkUrl(versionCode === null ? 'latest' : selected.versionCode)"
            color="primary"
            variant="flat"
            prepend-icon="mdi-download"
          >
            {{ versionCode === null ? '下载最新 APK' : '下载此版本 APK' }}
          </v-btn>
          <v-btn v-if="versionCode !== null" to="/android" variant="text">查看最新版本</v-btn>
        </v-card-actions>
      </v-card>
      <v-alert v-else type="info" variant="tonal" title="这个版本已下架或不存在" class="mb-6" />

      <v-sheet tag="h2" color="transparent" class="text-title-medium mb-3">已发布版本</v-sheet>
      <v-list border rounded="lg" bg-color="transparent" lines="two">
        <v-list-item
          v-for="release in releases"
          :key="release.versionCode"
          :title="release.versionName"
          :subtitle="androidReleaseSummary(release)"
          :to="{ name: 'androidDownload', params: { code: release.versionCode } }"
        >
          <template #append>
            <v-chip v-if="release.versionCode === latest?.versionCode" size="x-small" class="me-2">最新</v-chip>
            <v-icon icon="mdi-chevron-right" aria-hidden="true" />
          </template>
        </v-list-item>
      </v-list>
    </template>
  </v-container>
</template>
