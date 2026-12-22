<script setup lang="ts">
import { computed, reactive } from 'vue'
import { useDisplay } from 'vuetify'
import { useSearchFacetStore } from '@/store/searchFacetStore'
import {
  buildAdvancedSearchFilter,
  createEmptyAdvancedSearchCriteria,
  type AdvancedSearchCriteria
} from './advancedSearch'
import type { GallerySortOrder } from '@/type/types'
import type { GallerySearchSubmission } from '@/script/utils/gallerySort'

const isOpen = defineModel<boolean>({ required: true })

const props = withDefaults(
  defineProps<{
    sortOrder: GallerySortOrder
    includeAlbumMediaType?: boolean
    showAlbumMembership?: boolean
  }>(),
  {
    includeAlbumMediaType: true
  }
)

const emit = defineEmits<{
  search: [submission: GallerySearchSubmission]
}>()

const { smAndDown } = useDisplay()
const searchFacetStore = useSearchFacetStore()
const criteria = reactive<AdvancedSearchCriteria>(
  createEmptyAdvancedSearchCriteria(props.sortOrder)
)
const tagItems = computed(() => searchFacetStore.tags.map((facet) => facet.value))
const makeItems = computed(() => searchFacetStore.makes.map((facet) => facet.value))
const modelItems = computed(() => searchFacetStore.models.map((facet) => facet.value))
const albumMembershipOptions = [
  { value: 'all', label: '不限' },
  { value: 'in-album', label: '已加入相册' },
  { value: 'no-album', label: '未加入相册' }
] as const

function clearAll(): void {
  Object.assign(criteria, createEmptyAdvancedSearchCriteria())
}

function submitSearch(): void {
  emit('search', {
    query: buildAdvancedSearchFilter(criteria),
    sortOrder: criteria.sortOrder
  })
  isOpen.value = false
}
</script>

<template>
  <v-dialog v-model="isOpen" :fullscreen="smAndDown" max-width="600">
    <v-card class="d-flex flex-column">
      <v-toolbar color="transparent" class="px-4 flex-shrink-0">
        <v-icon class="mr-2">mdi-tune</v-icon>
        <v-toolbar-title>高级搜索</v-toolbar-title>
        <v-spacer />
        <v-btn icon="mdi-close" variant="text" aria-label="关闭" @click="isOpen = false" />
      </v-toolbar>

      <v-card-text class="flex-grow-1 overflow-y-auto">
        <v-text-field
          v-model="criteria.keyword"
          label="关键词"
          variant="outlined"
          density="comfortable"
          clearable
          hide-details
          autocomplete="off"
          class="mb-4"
        />

        <v-text-field
          v-model="criteria.filename"
          label="文件名"
          variant="outlined"
          density="comfortable"
          clearable
          hide-details
          autocomplete="off"
          class="mb-4"
        />

        <v-combobox
          v-model="criteria.tag"
          :items="tagItems"
          :hide-no-data="false"
          label="标签"
          menu-icon="mdi-menu-down"
          no-data-text="暂无标签"
          variant="outlined"
          density="comfortable"
          clearable
          hide-details
          autocomplete="off"
          class="mb-4"
        />

        <v-text-field
          v-model="criteria.extension"
          label="文件扩展名"
          placeholder="e.g. jpg, png, mp4"
          variant="outlined"
          density="comfortable"
          clearable
          hide-details
          autocomplete="off"
          class="mb-4"
        />

        <v-label text="相机" class="text-title-small mb-2" />
        <v-row density="comfortable" class="mb-4" aria-label="相机">
          <v-col cols="6">
            <v-combobox
              v-model="criteria.cameraMake"
              :items="makeItems"
              :hide-no-data="false"
              label="品牌"
              menu-icon="mdi-menu-down"
              no-data-text="暂无相机品牌"
              variant="outlined"
              density="comfortable"
              clearable
              hide-details
              autocomplete="off"
            />
          </v-col>
          <v-col cols="6">
            <v-combobox
              v-model="criteria.cameraModel"
              :items="modelItems"
              :hide-no-data="false"
              label="型号"
              menu-icon="mdi-menu-down"
              no-data-text="暂无相机型号"
              variant="outlined"
              density="comfortable"
              clearable
              hide-details
              autocomplete="off"
            />
          </v-col>
        </v-row>

        <v-label
          for="advanced-media-type-toggle"
          text="媒体类型"
          class="text-title-small mb-2"
        />
        <v-btn-toggle
          id="advanced-media-type-toggle"
          v-model="criteria.mediaType"
          mandatory
          color="primary"
          border
          divided
          class="d-flex"
          aria-label="媒体类型"
        >
          <v-btn value="all" class="flex-1-1-0 px-1" min-width="0">全部</v-btn>
          <v-btn value="image" class="flex-1-1-0 px-1" min-width="0">照片</v-btn>
          <v-btn value="video" class="flex-1-1-0 px-1" min-width="0">视频</v-btn>
          <v-btn
            v-if="props.includeAlbumMediaType"
            value="album"
            :disabled="criteria.albumMembership !== 'all'"
            class="flex-1-1-0 px-1"
            min-width="0"
          >
            相册
          </v-btn>
        </v-btn-toggle>

        <template v-if="props.showAlbumMembership">
          <v-label
            id="advanced-album-membership-label"
            text="相册归属"
            class="text-title-small mt-4 mb-2"
          />
          <v-btn-toggle
            v-model="criteria.albumMembership"
            :disabled="criteria.mediaType === 'album'"
            mandatory
            color="primary"
            border
            divided
            class="d-flex"
            role="group"
            aria-labelledby="advanced-album-membership-label"
          >
            <v-btn
              v-for="option in albumMembershipOptions"
              :key="option.value"
              :value="option.value"
              :aria-pressed="criteria.albumMembership === option.value"
              :prepend-icon="criteria.albumMembership === option.value ? 'mdi-check' : undefined"
              class="flex-1-1-0 px-1"
              min-width="0"
            >
              {{ option.label }}
            </v-btn>
          </v-btn-toggle>
        </template>

        <v-label
          for="advanced-sort-order-toggle"
          text="排序方式"
          class="text-title-small mt-4 mb-2"
        />
        <v-btn-toggle
          id="advanced-sort-order-toggle"
          v-model="criteria.sortOrder"
          mandatory
          color="primary"
          border
          divided
          class="d-flex"
          aria-label="排序方式"
        >
          <v-btn value="descending" class="flex-1-1-0 px-1" min-width="0">从新到旧</v-btn>
          <v-btn value="ascending" class="flex-1-1-0 px-1" min-width="0">从旧到新</v-btn>
          <v-btn value="random" class="flex-1-1-0 px-1" min-width="0">随机</v-btn>
        </v-btn-toggle>
      </v-card-text>

      <v-card-actions>
        <v-btn variant="text" @click="clearAll">清空</v-btn>
        <v-spacer />
        <v-btn color="primary" variant="elevated" @click="submitSearch">搜索</v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>
