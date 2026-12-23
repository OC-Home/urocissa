<script setup lang="ts">
import { computed, onMounted, onScopeDispose, shallowRef } from 'vue'
import { filesize } from 'filesize'
import {
  fetchLocationResources, updateLocationResource, type LocationResource, type LocationResourceState
} from '@/api/location'
import { tryWithMessageStore } from '@/script/utils/try_catch'

defineProps<{ readOnly: boolean }>()
const emit = defineEmits<{ installed: [count: number] }>()

const resources = shallowRef<LocationResource[]>([])
const loading = shallowRef(true)
const failed = shallowRef(false)
const selected = shallowRef<string>()
const pending = shallowRef<ReadonlySet<string>>(new Set())
let timer: ReturnType<typeof setTimeout> | undefined
let disposed = false
const isDisposed = () => disposed
let refreshing = false
let refreshAgain = false

const labels: Record<LocationResourceState, string> = {
  available: '可下载',
  queued: '排队中',
  downloading: '下载中',
  installing: '正在提取边界',
  paused: '已暂停',
  ready: '已安装',
  failed: '下载或安装失败'
}
const active = (resource: LocationResource) =>
  ['queued', 'downloading', 'installing'].includes(resource.state)
const managed = computed(() => resources.value.filter(resource => resource.state !== 'available'))
const choices = computed(() => resources.value.filter(resource => resource.state === 'available'))

function report(next: LocationResource[]) {
  resources.value = next
  emit('installed', next.filter(resource => resource.state === 'ready').length)
}

async function refresh() {
  if (isDisposed()) return
  if (refreshing) {
    refreshAgain = true
    return
  }
  clearTimeout(timer)
  refreshing = true
  try {
    const next = await fetchLocationResources()
    if (isDisposed() || refreshAgain) return
    report(next)
    failed.value = false
  } catch {
    if (!isDisposed()) failed.value = true
  } finally {
    refreshing = false
    loading.value = false
    if (refreshAgain) {
      refreshAgain = false
      void refresh()
    } else if (!isDisposed() && (failed.value || resources.value.some(active))) {
      timer = setTimeout(() => { void refresh() }, failed.value ? 3000 : 1200)
    }
  }
}

async function submit(id: string, action: 'start' | 'pause' | 'install') {
  if (pending.value.has(id)) return
  pending.value = new Set([...pending.value, id])
  try {
    const result = await tryWithMessageStore('mainId', () => updateLocationResource(id, action))
    if (result && !isDisposed()) {
      report(resources.value.map(resource => resource.id === id ? result : resource))
      if (selected.value === id) selected.value = undefined
      await refresh()
    }
  } finally {
    pending.value = new Set([...pending.value].filter(value => value !== id))
  }
}

function downloadProgress(resource: LocationResource): number {
  return resource.totalBytes !== null && resource.totalBytes > 0 ? 100 * resource.downloadedBytes / resource.totalBytes : 0
}

function downloadSummary(resource: LocationResource): string {
  const downloaded = filesize(resource.downloadedBytes)
  return resource.totalBytes === null ? downloaded : `${downloaded} / ${filesize(resource.totalBytes)}`
}

onMounted(() => { void refresh() })
onScopeDispose(() => {
  disposed = true
  clearTimeout(timer)
})
</script>

<template>
  <v-card flat border rounded="lg">
    <v-card-item title="行政边界资源" subtitle="按省份下载区县、乡镇和街道边界" />
    <v-card-actions>
      <v-btn
        :to="{ name: 'config', query: { tab: 'cache' } }"
        prepend-icon="mdi-folder-zip-outline"
        text="查看下载缓存"
        variant="text"
        size="small"
      />
    </v-card-actions>
    <v-progress-linear v-if="loading" indeterminate color="primary" aria-label="正在加载资源" />
    <v-alert v-if="failed" type="error" variant="tonal" class="ma-4" text="获取资源状态失败，正在重试。" />
    <v-card-text v-if="choices.length > 0" class="d-flex flex-wrap align-center ga-3">
      <v-select
        v-model="selected"
        :items="choices"
        item-title="name"
        item-value="id"
        label="选择省份"
        variant="outlined"
        density="comfortable"
        hide-details
        class="flex-grow-1"
        :disabled="readOnly"
      />
      <v-btn
        text="下载"
        prepend-icon="mdi-download"
        color="primary"
        variant="flat"
        :disabled="readOnly || !selected"
        :loading="selected !== undefined && pending.has(selected)"
        @click="selected && submit(selected, 'start')"
      />
    </v-card-text>

    <v-list v-if="managed.length > 0" bg-color="transparent" class="pa-0">
      <template v-for="resource in managed" :key="resource.id">
        <v-divider />
        <v-list-item :title="resource.name" lines="two">
          <template #subtitle>
            <v-list-item-subtitle class="text-wrap">
              {{ labels[resource.state] }}
              <template v-if="resource.state !== 'ready' && resource.downloadedBytes > 0">
                · {{ downloadSummary(resource) }}
              </template>
            </v-list-item-subtitle>
          </template>
          <template #append>
            <v-btn
              v-if="resource.state === 'queued' || resource.state === 'downloading'"
              text="暂停"
              size="small"
              variant="tonal"
              :disabled="readOnly"
              :loading="pending.has(resource.id)"
              @click="submit(resource.id, 'pause')"
            />
            <v-btn
              v-else-if="resource.state === 'paused' || resource.state === 'failed'"
              :text="resource.cacheBytes > 0 ? '重试安装' : resource.state === 'paused' ? '继续下载' : '重试'"
              size="small"
              variant="tonal"
              color="primary"
              :disabled="readOnly"
              :loading="pending.has(resource.id)"
              @click="submit(resource.id, resource.cacheBytes > 0 ? 'install' : 'start')"
            />
          </template>
          <v-progress-linear
            v-if="active(resource)"
            :model-value="downloadProgress(resource)"
            :indeterminate="resource.state !== 'downloading' || !resource.totalBytes"
            :aria-label="`${resource.name}资源进度`"
            color="primary"
            rounded
            class="mt-2"
          />
          <v-alert
            v-if="resource.error"
            type="error"
            variant="tonal"
            density="compact"
            class="mt-2 text-break"
            :text="resource.error"
          />
        </v-list-item>
      </template>
    </v-list>
    <v-card-actions class="px-4">
      <v-btn
        href="https://www.openstreetmap.org/copyright"
        target="_blank"
        rel="noopener noreferrer"
        size="small"
        variant="text"
        text="© OpenStreetMap 贡献者 · Geofabrik"
      />
    </v-card-actions>
  </v-card>
</template>
