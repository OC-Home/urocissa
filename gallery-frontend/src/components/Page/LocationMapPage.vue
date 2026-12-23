<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { fetchLocationMap, type LocationMapData, type MapArea } from '@/api/location'
import { useInitializedStore } from '@/store/initializedStore'
import PageTemplate from './PageLayout/PageTemplate.vue'
import LocationMapCanvas from './LocationMap/LocationMapCanvas.vue'
import LocationMapPhotos from './LocationMap/LocationMapPhotos.vue'

const route = useRoute()
const router = useRouter()
const initialized = useInitializedStore('mainId')
const selected = computed(() => typeof route.query.area === 'string' ? route.query.area : undefined)
const query = computed(() => typeof route.query.q === 'string' ? route.query.q : '')
const cluster = computed(() => typeof route.query.cluster === 'string' ? route.query.cluster : undefined)
const draft = shallowRef(query.value)
const page = shallowRef(1)
const results = shallowRef<LocationMapData>()
const areas = computed(() => results.value?.areas ?? [])
const loading = shallowRef(true)
const failed = shallowRef(false)
const browsable = computed(() => areas.value.filter(area => area.id !== selected.value))
let controller: AbortController | undefined

async function load() {
  controller?.abort()
  const request = new AbortController()
  controller = request
  loading.value = true
  failed.value = false
  try {
    const response = await fetchLocationMap(selected.value, query.value, cluster.value, page.value, request.signal)
    if (!request.signal.aborted) results.value = response
  } catch {
    if (!request.signal.aborted) failed.value = true
  } finally {
    if (!request.signal.aborted) loading.value = false
  }
}

function select(areaId?: string) {
  if (areaId === selected.value && query.value === '' && cluster.value === undefined) return
  void router.push({ name: 'locationMap', query: { area: areaId } })
}

function search() {
  void router.push({ name: 'locationMap', query: { q: draft.value.trim() || undefined } })
}

function selectCluster(value: string | null) {
  void router.push({ name: 'locationMap', query: { area: selected.value, cluster: value ?? undefined } })
}

function changePage(next: number) {
  page.value = next
  void load()
}

const subtitle = (area: MapArea) => `${area.count.toLocaleString('zh-CN')} 项媒体`
watch([selected, query, cluster], () => {
  draft.value = query.value
  page.value = 1
  void load()
}, { immediate: true })
onMounted(() => { initialized.initialized = true })
onBeforeUnmount(() => {
  controller?.abort()
  initialized.initialized = false
})
</script>

<template>
  <PageTemplate preset="card" width="full">
    <template #content>
      <v-card flat border rounded="lg" class="mb-4">
        <v-card-text>
          <v-form class="d-flex flex-wrap ga-3 align-center" @submit.prevent="search">
            <v-text-field
              :model-value="draft"
              variant="outlined"
              density="comfortable"
              label="搜索拍摄地点"
              clearable
              hide-details
              class="flex-grow-1"
              @update:model-value="draft = $event ?? ''"
            />
            <v-btn type="submit" variant="tonal" color="primary" prepend-icon="mdi-magnify" text="搜索" />
          </v-form>
          <v-sheet v-if="selected !== undefined || query !== ''" color="transparent" class="d-flex flex-wrap ga-1 mt-3">
            <v-btn variant="text" size="small" text="所有地点" @click="select()" />
            <v-btn
              v-for="item in results?.path"
              :key="item.id"
              :text="item.name"
              :variant="item.id === selected ? 'tonal' : 'text'"
              :aria-current="item.id === selected ? 'page' : undefined"
              size="small"
              @click="select(item.id)"
            />
          </v-sheet>
        </v-card-text>
        <v-progress-linear v-if="loading" indeterminate color="primary" aria-label="正在读取地点" />
      </v-card>

      <v-alert v-if="failed" type="error" variant="tonal" title="无法读取拍摄地点">
        <template #append>
          <v-btn text="重试" variant="text" @click="load" />
        </template>
      </v-alert>
      <v-empty-state
        v-else-if="results && areas.length === 0 && results.photos.length === 0"
        icon="mdi-map-marker-off-outline"
        :title="query ? '没有匹配的地点' : '暂无拍摄地点'"
        :text="query ? '可用省、市、区县、乡镇或街道名称搜索。' : '完成地点分析后，照片和视频会显示在地图上。'"
      >
        <template v-if="!query" #actions>
          <v-btn
            :to="{ name: 'config', query: { tab: 'resources' } }"
            color="primary"
            variant="tonal"
            text="前往地点任务"
          />
        </template>
      </v-empty-state>
      <v-row v-else-if="results" density="comfortable">
        <v-col cols="12" lg="7" class="min-w-0">
          <LocationMapCanvas :areas="areas" :selected="selected" @select="select" />
        </v-col>
        <v-col cols="12" lg="5" class="min-w-0">
          <v-list v-if="browsable.length > 0" border rounded="lg" bg-color="transparent" class="mb-4">
            <v-list-subheader>行政区</v-list-subheader>
            <template v-for="item in browsable" :key="item.id">
              <v-divider />
              <v-list-item
                :title="item.name"
                :subtitle="subtitle(item)"
                prepend-icon="mdi-map-marker-outline"
                append-icon="mdi-chevron-right"
                lines="two"
                @click="select(item.id)"
              />
            </template>
          </v-list>
          <v-autocomplete
            v-if="selected !== undefined && (cluster !== undefined || results.clusters.length > 1)"
            :model-value="cluster"
            :items="results.clusters"
            label="拍摄点分组"
            variant="outlined"
            density="comfortable"
            clearable
            hide-details
            class="mb-4"
            @update:model-value="selectCluster"
          />
          <LocationMapPhotos
            v-if="selected !== undefined || query !== ''"
            :photos="results.photos"
            :total="results.total"
            :page="page"
            :page-size="results.photoPageSize"
            :loading="loading"
            @page="changePage"
          />
        </v-col>
      </v-row>
    </template>
  </PageTemplate>
</template>
