<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import PageTemplate from '@/components/Page/PageLayout/PageTemplate.vue'
import { useInitializedStore } from '@/store/initializedStore'
import { useMessageStore } from '@/store/messageStore'
import {
  androidReleaseSummary,
  readAndroidReleases,
  type AndroidRelease
} from '@/api/androidReleases'
import AndroidReleaseDialog from './AndroidReleaseDialog.vue'

const initialized = useInitializedStore('mainId')
const messages = useMessageStore('mainId')
const releases = shallowRef<AndroidRelease[]>([])
const loading = ref(true)
const failed = ref(false)
const dialog = shallowRef<{ mode: 'upload' | 'edit' | 'delete'; release?: AndroidRelease } | null>(null)

async function load() {
  loading.value = true
  failed.value = false
  try {
    releases.value = await readAndroidReleases(true)
  } catch {
    failed.value = true
  } finally {
    loading.value = false
  }
}

function saved(release: AndroidRelease) {
  const uploaded = dialog.value?.mode === 'upload'
  releases.value = [...releases.value.filter(item => item.versionCode !== release.versionCode), release]
    .sort((left, right) => right.versionCode - left.versionCode)
  dialog.value = null
  messages.success(uploaded ? 'APK 已上传，可编辑版本说明并发布。' : '版本已保存。')
}

function deleted(code: number) {
  releases.value = releases.value.filter(item => item.versionCode !== code)
  dialog.value = null
  messages.success('版本已删除。')
}

onMounted(() => {
  initialized.initialized = true
  void load()
})
onBeforeUnmount(() => { initialized.initialized = false })
</script>

<template>
  <PageTemplate preset="card" width="default">
    <template #content>
      <v-sheet class="d-flex flex-wrap align-center justify-space-between ga-2 mb-4">
        <v-btn color="primary" variant="flat" prepend-icon="mdi-upload" :disabled="loading || failed" @click="dialog = { mode: 'upload' }">
          上传 APK
        </v-btn>
        <v-btn to="/android" variant="text" prepend-icon="mdi-open-in-new">打开下载页</v-btn>
      </v-sheet>

      <v-progress-linear v-if="loading" indeterminate color="primary" aria-label="加载版本" />
      <v-alert v-else-if="failed" type="error" variant="tonal" title="暂时无法加载 APK 版本">
        <template #append>
          <v-btn variant="text" @click="load">重试</v-btn>
        </template>
      </v-alert>
      <v-empty-state v-else-if="releases.length === 0" icon="mdi-android" title="尚未上传任何 APK" />
      <v-list v-else border rounded="lg" bg-color="transparent" lines="two">
        <template v-for="(release, index) in releases" :key="release.versionCode">
          <v-divider v-if="index > 0" />
          <v-list-item :title="release.versionName" :subtitle="`版本号 ${release.versionCode} · ${androidReleaseSummary(release)}`">
            <template #append>
              <v-chip
                size="small" :color="release.publishedAt === null ? undefined : 'success'"
                variant="tonal" class="me-2"
              >
                {{ release.publishedAt === null ? '未发布' : '已发布' }}
              </v-chip>
              <v-btn
                icon="mdi-pencil-outline" variant="text" size="small"
                :aria-label="`编辑 ${release.versionName}`" @click="dialog = { mode: 'edit', release }"
              />
              <v-btn
                icon="mdi-delete-outline" color="error" variant="text" size="small"
                :aria-label="`删除 ${release.versionName}`" @click="dialog = { mode: 'delete', release }"
              />
            </template>
          </v-list-item>
        </template>
      </v-list>

      <AndroidReleaseDialog
        v-if="dialog" v-bind="dialog"
        @close="dialog = null" @saved="saved" @deleted="deleted"
      />
    </template>
  </PageTemplate>
</template>
