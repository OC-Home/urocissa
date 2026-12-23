<script setup lang="ts">
import { computed, onMounted, shallowRef } from 'vue'
import { applyLocationTags, fetchLocationPreview, type LocationPreview } from '@/api/location'
import { useCollectionReloadStore } from '@/store/collectionReloadStore'
import { useConfigStore } from '@/store/configStore'
import { useMessageStore } from '@/store/messageStore'
import { useSearchFacetStore } from '@/store/searchFacetStore'
import { getThumbnailSrc } from '@/script/utils/thumbnail'
import { tryWithMessageStore } from '@/script/utils/try_catch'

const props = defineProps<{ jobId: string; readOnly: boolean }>()
const messages = useMessageStore('mainId')
const collection = useCollectionReloadStore('mainId')
const config = useConfigStore('mainId')
const facets = useSearchFacetStore()
const page = shallowRef(1)
const preview = shallowRef<LocationPreview>()
const loading = shallowRef(false)
const failed = shallowRef(false)
const applying = shallowRef<number | 'all'>()
const pageCount = computed(() => Math.ceil((preview.value?.totalGroups ?? 0) / 24))

async function load(nextPage = 1) {
  if (loading.value) return
  loading.value = true
  try {
    const result = await tryWithMessageStore('mainId', () => fetchLocationPreview(props.jobId, nextPage))
    failed.value = !result
    if (result) {
      page.value = nextPage
      preview.value = result
    }
  } finally {
    loading.value = false
  }
}

async function apply(groupId?: number) {
  if (applying.value !== undefined) return
  applying.value = groupId ?? 'all'
  try {
    await tryWithMessageStore('mainId', async () => {
      await applyLocationTags(props.jobId, groupId)
      facets.clearAll()
      collection.requestGalleryMutationRefresh()
      collection.requestMainCollectionReload()
      messages.success('已添加地点标签。')
      await facets.fetchFacets()
    })
  } finally {
    applying.value = undefined
  }
}

onMounted(() => { void load() })
</script>

<template>
  <v-sheet color="transparent" class="mb-4">
    <v-progress-linear v-if="loading" indeterminate aria-label="正在加载地点分组" />
    <v-alert v-if="failed" type="error" variant="tonal" title="无法读取地点分组">
      <template #append>
        <v-btn variant="text" text="重试" @click="load(page)" />
      </template>
    </v-alert>
    <template v-else-if="preview">
      <v-list bg-color="transparent" border rounded="lg" class="mb-3">
        <v-list-item :title="`${preview.totalGroups.toLocaleString('zh-CN')} 个地点分组`">
          <v-list-item-subtitle class="text-wrap">
            无坐标 {{ preview.noCoordinates }} 项 · 未匹配到已下载的边界 {{ preview.unmatched }} 项
          </v-list-item-subtitle>
        </v-list-item>
      </v-list>
      <v-btn
        v-if="preview.totalGroups > 0"
        text="给所有分组打标签"
        prepend-icon="mdi-tag-multiple-outline"
        color="primary"
        variant="flat"
        class="mb-3"
        :disabled="readOnly || applying !== undefined"
        :loading="applying === 'all'"
        @click="apply()"
      />
      <v-list v-if="preview.groups.length" bg-color="transparent" border rounded="lg">
        <template v-for="(group, index) in preview.groups" :key="group.id">
          <v-divider v-if="index > 0" />
          <v-list-item>
            <v-list-item-title class="text-wrap">{{ group.label }}</v-list-item-title>
            <v-list-item-subtitle class="text-wrap">
              {{ group.count }} 项 · {{ group.latitude.toFixed(4) }}, {{ group.longitude.toFixed(4) }}
            </v-list-item-subtitle>
            <v-sheet
              v-if="!config.disableImg && group.samples.length"
              color="transparent"
              class="d-flex flex-wrap ga-2 my-2"
            >
              <v-img
                v-for="sample in group.samples"
                :key="sample.id"
                :src="getThumbnailSrc(sample.id, sample.cacheVersion)"
                :alt="sample.name"
                :width="54"
                :height="54"
                rounded
                cover
                class="flex-grow-0"
              />
            </v-sheet>
            <v-btn
              text="添加该组标签"
              variant="tonal"
              size="small"
              class="mt-2"
              :loading="applying === group.id"
              :disabled="readOnly || applying !== undefined || group.count === 0"
              @click="apply(group.id)"
            />
          </v-list-item>
        </template>
      </v-list>
      <v-pagination
        v-if="pageCount > 1"
        :model-value="page"
        :length="pageCount"
        :total-visible="3"
        :disabled="loading"
        density="comfortable"
        aria-label="地点分组分页"
        @update:model-value="load"
      />
    </template>
  </v-sheet>
</template>
