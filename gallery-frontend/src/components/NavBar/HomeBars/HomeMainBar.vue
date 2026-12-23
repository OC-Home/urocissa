<script setup lang="ts">
import { computed, shallowRef, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useDisplay, useTheme } from 'vuetify'
import { useCollectionStore } from '@/store/collectionStore'
import { useFilterStore } from '@/store/filterStore'
import { useConfigStore } from '@/store/configStore'
import { usePrefetchStore } from '@/store/prefetchStore'
import ThumbnailSize from '@/components/Page/Config/ThumbnailSize.vue'
import { useInitializedStore } from '@/store/initializedStore'
import GalleryBrand from '@/components/Page/PageLayout/GalleryBrand.vue'
import { galleryNavigation } from '@/components/Page/PageLayout/navigation'
import { useConstStore } from '@/store/constStore'
import AddPhotosMenu from './AddPhotosMenu.vue'
import { useMessageStore } from '@/store/messageStore'
import { useSavedSearchStore } from '@/store/savedSearchStore'
import { useCollectionReloadStore } from '@/store/collectionReloadStore'
import EditBar from '@/components/NavBar/EditBar.vue'
import AccountMenu from '@/components/Account/AccountMenu.vue'
import ProgressBar from '@/components/NavBar/ProgressBar.vue'
import GallerySearchControl from '@/components/Search/GallerySearchControl.vue'
import { createGallerySearchRouteUpdate } from '@/components/Search/gallerySearchRoute'
import SavedSearchNameDialog from '@/components/SavedSearch/SavedSearchNameDialog.vue'
import AlbumOrganizer from '@/components/Album/AlbumOrganizer.vue'
import { describeGalleryFilters } from '@/components/Search/galleryFilterChips'
import {
  canSaveSearch,
  getSavedSearchContext,
  SAVED_SEARCH_ADDED_MESSAGE
} from '@/components/SavedSearch/savedSearchRoute'
import BtnCreateAlbum from '@Menu/MenuButton/BtnCreateAlbum.vue'
import type { GallerySortOrder, SavedSearchContext } from '@/type/types'
import {
  parseGallerySortOrder,
  type GallerySearchSubmission
} from '@/script/utils/gallerySort'

const prefetchStore = usePrefetchStore('mainId')
const configStore = useConfigStore('mainId')
const initializedStore = useInitializedStore('mainId')
const searchControl = shallowRef<InstanceType<typeof GallerySearchControl>>()
const filterStore = useFilterStore('mainId')
const constStore = useConstStore('mainId')
const collectionStore = useCollectionStore('mainId')
const messageStore = useMessageStore('mainId')
const savedSearchStore = useSavedSearchStore()
const collectionReloadStore = useCollectionReloadStore('mainId')
const vuetifyTheme = useTheme()
const { smAndDown } = useDisplay()
const route = useRoute()
const router = useRouter()
const searchQuery = shallowRef<string | null>(null)
const showSaveSearchDialog = shallowRef(false)
const pendingSavedSearch = shallowRef<{
  context: SavedSearchContext
  query: string
  sortOrder: GallerySortOrder
} | null>(null)
const loading = shallowRef(false)
const albumOrganizerOpen = shallowRef(false)
const albumOrganizerSaving = shallowRef(false)
const isUploadPage = computed(() => route.name === 'upload')
const isAccountPage = computed(() => route.name === 'account' || route.name === 'androidReleases')
const savedSearchContext = computed(() => getSavedSearchContext(route))
const activeSearch = computed(() => typeof route.query.search === 'string' ? route.query.search : '')
const filters = computed(() => describeGalleryFilters(activeSearch.value))
const canOrganizeAlbums = computed(() =>
  route.meta.level === 1 && savedSearchContext.value !== null &&
  savedSearchContext.value !== 'albums' && savedSearchContext.value !== 'trashed' &&
  configStore.config?.readOnlyMode !== true
)
const canSelectResults = computed(() =>
  initializedStore.initialized && !prefetchStore.refreshing && !prefetchStore.loadFailed &&
  prefetchStore.timestamp !== null && prefetchStore.dataLength > 0
)
const allResultsSelected = computed(() =>
  prefetchStore.dataLength > 0 &&
  collectionStore.selectedCount(prefetchStore.dataLength) === prefetchStore.dataLength
)
const currentSortOrder = computed(() => parseGallerySortOrder(route.query.sort))
const canSaveCurrentSearch = computed(() =>
  canSaveSearch(savedSearchContext.value, searchQuery.value)
)
const suggestedSavedSearchName = computed(() =>
  Array.from(pendingSavedSearch.value?.query ?? '')
    .slice(0, 80)
    .join('')
)
const existingSavedSearchNames = computed(() =>
  savedSearchStore.searches.map((search) => search.name)
)

const title = computed(() => {
  if (route.meta.baseName === 'account') return '账号管理'
  if (route.meta.baseName === 'androidReleases') return 'Android 版本管理'
  const page = galleryNavigation.find(item => item.name === route.meta.baseName)
  return page?.title ?? (isUploadPage.value ? '上传' : '设置')
})
const sorts = [
  { value: 'descending', title: '时间从新到旧', icon: 'mdi-sort-descending' },
  { value: 'ascending', title: '时间从旧到新', icon: 'mdi-sort-ascending' },
  { value: 'random', title: '随机排列', icon: 'mdi-shuffle' }
] as const
const currentSort = computed(() => sorts.find(item => item.value === currentSortOrder.value) ?? sorts[0])

async function applySearchState({
  query: rawQuery,
  sortOrder
}: GallerySearchSubmission): Promise<void> {
  const { normalizedSearch, routeQuery } = createGallerySearchRouteUpdate(
    route.query,
    'search',
    { query: rawQuery, sortOrder }
  )
  filterStore.searchString = normalizedSearch === '' ? null : normalizedSearch

  const location = {
    path: route.path,
    query: routeQuery
  }
  if (
    sortOrder === 'random' &&
    router.resolve(location).fullPath === route.fullPath
  ) {
    collectionReloadStore.requestMainCollectionReload()
    return
  }

  await router.replace(location)
}

async function handleSearch(query: string): Promise<void> {
  await applySearchState({ query, sortOrder: currentSortOrder.value })
}

async function removeFilter(query: string): Promise<void> {
  if (albumOrganizerSaving.value) return
  albumOrganizerOpen.value = false
  collectionStore.clearSelection()
  await handleSearch(query)
}

function selectSearchResults(): void {
  if (!canSelectResults.value || albumOrganizerSaving.value) return
  collectionStore.editModeOn = true
  collectionStore.selectAll()
}

async function handleAdvancedSearch(
  submission: GallerySearchSubmission
): Promise<void> {
  await applySearchState(submission)
}

async function handleSort(sortOrder: GallerySortOrder): Promise<void> {
  await applySearchState({
    query: searchQuery.value ?? '',
    sortOrder
  })
}

function openSaveSearchDialog(query: string): void {
  const context = savedSearchContext.value
  const normalizedQuery = query.trim()
  if (context === null || normalizedQuery === '') return

  pendingSavedSearch.value = {
    context,
    query: normalizedQuery,
    sortOrder: currentSortOrder.value
  }
  showSaveSearchDialog.value = true
}

async function saveSearch(name: string): Promise<void> {
  const pending = pendingSavedSearch.value
  if (pending === null) return

  const succeeded = await savedSearchStore.create({
    name,
    context: pending.context,
    query: pending.query,
    sortOrder: pending.sortOrder
  })
  if (!succeeded) return

  showSaveSearchDialog.value = false
  pendingSavedSearch.value = null
  messageStore.success(SAVED_SEARCH_ADDED_MESSAGE)
}

watchEffect(() => {
  searchQuery.value =
    typeof filterStore.searchString === 'string' ? filterStore.searchString : null
})
</script>

<template>
  <AlbumOrganizer
    v-if="canOrganizeAlbums || albumOrganizerSaving"
    v-model="albumOrganizerOpen"
    v-model:saving="albumOrganizerSaving"
    :ready="canOrganizeAlbums && canSelectResults"
    :media-only="filters.mediaOnly || savedSearchContext === 'videos'"
  />
  <v-sheet class="flex-shrink-0">
    <template v-if="!collectionStore.editModeOn">
      <v-toolbar color="surface" :height="smAndDown ? 54 : 76" class="px-3 px-md-6">
        <GalleryBrand v-if="smAndDown" />
        <v-sheet v-else-if="!savedSearchContext" tag="h1" class="ma-0 text-headline-small font-weight-bold">{{ title }}</v-sheet>
        <v-spacer v-if="smAndDown || !savedSearchContext" />
        <GallerySearchControl
          v-if="savedSearchContext"
          ref="searchControl"
          v-model="searchQuery"
          :sort-order="currentSortOrder"
          :can-save="canSaveCurrentSearch"
          :show-album-membership="savedSearchContext !== 'albums'"
          :desktop-end-gap="0"
          narrow-activator="icon"
          separate-sort
          @search="handleSearch"
          @advanced-search="handleAdvancedSearch"
          @sort="handleSort"
          @save="openSaveSearchDialog"
        />
        <AddPhotosMenu v-if="!isUploadPage && !isAccountPage" />
        <v-btn
          v-if="!smAndDown"
          class="ms-4"
          :icon="vuetifyTheme.current.value.dark ? 'mdi-weather-sunny' : 'mdi-weather-night'"
          :aria-label="vuetifyTheme.current.value.dark ? '切换到浅色' : '切换到深色'"
          @click="constStore.toggleTheme(vuetifyTheme)"
        />
        <AccountMenu v-if="!smAndDown || isAccountPage" />
      </v-toolbar>

      <v-divider v-if="smAndDown" class="mx-3" />
      <v-toolbar v-if="savedSearchContext || smAndDown" color="surface" :height="smAndDown ? 48 : 64" class="px-3 px-md-6">
        <v-sheet tag="h1" class="ma-0 font-weight-bold text-headline-small text-md-headline-large text-no-wrap">{{ title }}</v-sheet>
        <v-sheet v-if="savedSearchContext && initializedStore.initialized" class="ms-3 text-medium-emphasis text-body-medium text-md-body-large text-no-wrap">
          {{ prefetchStore.dataLength.toLocaleString() }} 项
        </v-sheet>
        <v-spacer />
        <template v-if="savedSearchContext">
          <v-btn v-if="smAndDown" icon="mdi-tune" aria-label="高级搜索" @click="searchControl?.openAdvancedSearch()" />
          <v-menu>
            <template #activator="{ props }">
              <v-btn v-if="smAndDown" v-bind="props" :icon="currentSort.icon" aria-label="排序" />
              <v-btn v-else v-bind="props" append-icon="mdi-chevron-down" rounded="lg">
                {{ currentSort.value === 'descending' && savedSearchContext !== 'albums' ? '按拍摄时间' : currentSort.title }}
              </v-btn>
            </template>
            <v-list rounded="lg" slim>
              <v-list-item
                v-for="sort in sorts" :key="sort.value" :title="sort.title"
                :active="currentSortOrder === sort.value" color="primary" :prepend-icon="sort.icon" @click="handleSort(sort.value)" />
            </v-list>
          </v-menu>
          <v-divider v-if="!smAndDown" vertical inset class="mx-2" />
          <v-menu v-if="!smAndDown" :close-on-content-click="false" location="bottom end" width="340">
            <template #activator="{ props }">
              <v-btn v-bind="props" icon="mdi-view-grid-outline" aria-label="缩略图大小" />
            </template>
            <v-list rounded="lg">
              <ThumbnailSize />
              <v-divider />
              <v-list-item to="/setting" title="全部显示设置" prepend-icon="mdi-cog-outline" />
            </v-list>
          </v-menu>
          <BtnCreateAlbum v-if="!smAndDown && savedSearchContext === 'albums' && !configStore.config?.readOnlyMode" v-model="loading" />
          <v-menu>
            <template #activator="{ props }">
              <v-btn v-bind="props" icon="mdi-dots-horizontal" aria-label="更多操作" />
            </template>
            <v-list rounded="lg" slim>
              <v-list-item
                prepend-icon="mdi-check-circle-outline" title="选择项目"
                :disabled="!canSelectResults" @click="collectionStore.editModeOn = true" />
              <v-list-item prepend-icon="mdi-cog-outline" title="显示设置" to="/setting" />
            </v-list>
          </v-menu>
        </template>
      </v-toolbar>
    </template>
    <v-sheet
      v-if="canOrganizeAlbums && filters.chips.length > 0"
      class="d-flex flex-wrap align-center ga-2 px-3 px-md-6 pb-2"
      :class="{ 'pt-2': collectionStore.editModeOn }"
      aria-label="当前筛选"
    >
      <v-chip
        v-for="(chip, index) in filters.chips"
        :key="`${activeSearch}-${index}`"
        :title="chip.label"
        :close-label="`移除筛选：${chip.label}`"
        :disabled="albumOrganizerSaving"
        color="primary"
        variant="tonal"
        size="small"
        closable
        class="filter-chip"
        @click:close="removeFilter(chip.remainingQuery)"
      >
        {{ chip.label }}
      </v-chip>
      <v-btn
        v-if="prefetchStore.dataLength > 0"
        variant="outlined"
        color="primary"
        rounded="lg"
        size="small"
        :disabled="!canSelectResults || allResultsSelected || albumOrganizerSaving"
        @click="selectSearchResults"
      >
        {{ allResultsSelected ? '已全选' : '全选' }} {{ prefetchStore.dataLength.toLocaleString() }} 项
      </v-btn>
    </v-sheet>
    <EditBar
      v-if="collectionStore.editModeOn"
      :show-album-organizer="canOrganizeAlbums"
      :album-organizer-disabled="!canSelectResults || albumOrganizerSaving"
      :album-organizer-open="albumOrganizerOpen"
      @organize="albumOrganizerOpen = true"
    />
    <ProgressBar isolation-id="mainId" />
  </v-sheet>

  <SavedSearchNameDialog
    v-if="pendingSavedSearch !== null"
    v-model="showSaveSearchDialog"
    title="保存搜索"
    :initial-name="suggestedSavedSearchName"
    :existing-names="existingSavedSearchNames"
    :loading="savedSearchStore.mutating"
    @submit="saveSearch"
  />
</template>

<style scoped>
.filter-chip {
  max-inline-size: min(100%, 20rem);
}

.filter-chip :deep(.v-chip__content) {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
}
</style>
