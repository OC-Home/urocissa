<script setup lang="ts">
import { computed, onMounted, onScopeDispose, shallowRef } from 'vue'
import { filesize } from 'filesize'
import { clearLocationCache, fetchLocationResources, updateLocationResource, type LocationResource } from '@/api/location'
import { useConfigStore } from '@/store/configStore'
import { useMessageStore } from '@/store/messageStore'
import { tryWithMessageStore } from '@/script/utils/try_catch'

const config = useConfigStore('mainId')
const messages = useMessageStore('mainId')
const resources = shallowRef<LocationResource[]>()
const pending = shallowRef<string>()
const confirming = shallowRef<string>()
const failed = shallowRef(false)
const readOnly = computed(() => config.config?.readOnlyMode === true)
const cached = computed(() => resources.value?.filter(item => item.cacheBytes > 0) ?? [])
const total = computed(() => cached.value.reduce((sum, item) => sum + item.cacheBytes, 0))
const active = (item: LocationResource) => ['queued', 'downloading', 'installing'].includes(item.state)
let timer: ReturnType<typeof setTimeout> | undefined
let refreshRequest: AbortController | undefined
let disposed = false

async function refresh() {
  if (disposed) return
  clearTimeout(timer)
  refreshRequest?.abort()
  const request = new AbortController()
  refreshRequest = request
  try {
    const next = await fetchLocationResources(request.signal)
    if (request.signal.aborted) return
    resources.value = next
    failed.value = false
  } catch {
    if (request.signal.aborted) return
    failed.value = true
  }
  if (resources.value?.some(active) === true) {
    timer = setTimeout(() => { void refresh() }, 1500)
  }
}

async function mutate(item: LocationResource, remove: boolean) {
  if (pending.value !== undefined || readOnly.value || active(item)) return
  pending.value = item.id
  clearTimeout(timer)
  refreshRequest?.abort()
  try {
    const next = await tryWithMessageStore('mainId', () =>
      remove ? clearLocationCache(item.id) : updateLocationResource(item.id, 'install'))
    if (next !== undefined) {
      resources.value = resources.value?.map(current => current.id === item.id ? next : current)
      confirming.value = undefined
      messages.success(remove ? '已删除压缩包缓存。' : '已提交本地安装任务。')
    }
    await refresh()
  } finally {
    pending.value = undefined
  }
}

onMounted(() => {
  void config.fetchConfig()
  void refresh()
})
onScopeDispose(() => {
  disposed = true
  refreshRequest?.abort()
  clearTimeout(timer)
})
</script>

<template>
  <v-card flat border rounded="lg">
    <v-card-item
      title="行政边界下载缓存"
      :subtitle="resources ? `${cached.length} 个压缩包 · ${filesize(total)}` : undefined"
    />
    <v-progress-linear v-if="!resources && !failed" indeterminate aria-label="读取下载缓存" />
    <v-alert v-if="failed" type="error" variant="tonal" class="ma-4" title="无法读取缓存">
      <template #append>
        <v-btn variant="text" text="重试" @click="refresh" />
      </template>
    </v-alert>
    <v-empty-state
      v-else-if="resources && cached.length === 0"
      icon="mdi-database-outline"
      title="暂无已下载的压缩包"
      text="下载完成的行政边界包会保留在这里，可以本地重试安装。"
    />
    <v-list v-else-if="cached.length > 0" bg-color="transparent">
      <template v-for="item in cached" :key="item.id">
        <v-divider />
        <v-list-item :title="item.name" prepend-icon="mdi-folder-zip-outline">
          <v-list-item-subtitle class="text-wrap">
            {{ filesize(item.cacheBytes) }} · {{ item.state === 'ready' ? '索引已安装' : active(item) ? '处理中' : item.state === 'failed' ? '安装失败' : '等待安装' }}
          </v-list-item-subtitle>
          <v-alert v-if="item.error" type="error" variant="tonal" density="compact" class="mt-2 text-break" :text="item.error" />
          <v-alert
            v-if="confirming === item.id"
            type="warning"
            variant="tonal"
            density="compact"
            class="mt-2"
            text="删除压缩包会释放磁盘空间。已安装的边界索引仍可使用。"
          />
          <v-sheet color="transparent" class="d-flex flex-wrap ga-2 mt-2">
            <template v-if="confirming === item.id">
              <v-btn size="small" variant="text" text="取消" @click="confirming = undefined" />
              <v-btn
                size="small"
                variant="tonal"
                color="error"
                text="确认删除"
                :loading="pending === item.id"
                :disabled="readOnly || active(item)"
                @click="mutate(item, true)"
              />
            </template>
            <template v-else>
              <v-btn
                v-if="item.state !== 'ready'"
                size="small"
                variant="tonal"
                color="primary"
                text="用本地缓存安装"
                :loading="pending === item.id"
                :disabled="readOnly || active(item)"
                @click="mutate(item, false)"
              />
              <v-btn
                size="small"
                variant="text"
                color="error"
                text="删除压缩包"
                :disabled="readOnly || active(item) || pending !== undefined"
                @click="confirming = item.id"
              />
            </template>
          </v-sheet>
        </v-list-item>
      </template>
    </v-list>
  </v-card>
</template>
