<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useSearchFacetStore } from '@/store/searchFacetStore'
import { useInitializedStore } from '@/store/initializedStore'
import { searchByFacet, type FacetSearchScope, type FacetSearchField } from '@utils/getter'
import type { SearchFacets } from '@type/types'
import FacetTable from './TagsPage/FacetTable.vue'
import PageTemplate from './PageLayout/PageTemplate.vue'

interface ScopeState {
  data: SearchFacets | null
  loading: boolean
  error: boolean
  pending: Promise<void> | null
}

const initializedStore = useInitializedStore('mainId')
const searchFacetStore = useSearchFacetStore()
const route = useRoute()
const router = useRouter()

const scopeState = reactive<Record<FacetSearchScope, ScopeState>>({
  all: { data: null, loading: false, error: false, pending: null },
  trashed: { data: null, loading: false, error: false, pending: null }
})

const selectedScope = computed<FacetSearchScope>(() =>
  route.query.scope === 'trashed' ? 'trashed' : 'all'
)
const currentState = computed(() => scopeState[selectedScope.value])
const currentFacets = computed(() => currentState.value.data)

function normalizeScopeQuery(): void {
  const rawScope = route.query.scope
  if (rawScope === undefined || rawScope === 'trashed') return

  const query = { ...route.query }
  delete query.scope
  void router.replace({ path: route.path, query })
}

function setScope(value: unknown): void {
  if (value !== 'all' && value !== 'trashed') return

  const query = { ...route.query }
  if (value === 'trashed') query.scope = value
  else delete query.scope

  void router.replace({ path: route.path, query })
}

async function ensureScopeLoaded(scope: FacetSearchScope, force = false): Promise<void> {
  const state = scopeState[scope]
  if (!force && state.data !== null) return
  if (state.pending !== null) return state.pending

  state.loading = true
  state.error = false

  const pending = (async () => {
    try {
      const facets = await searchFacetStore.fetchFacetsForTrashState(scope === 'trashed')
      if (facets === undefined) state.error = true
      else state.data = facets
    } catch {
      state.error = true
    } finally {
      state.loading = false
      state.pending = null
    }
  })()

  state.pending = pending
  await pending
}

function retryCurrentScope(): void {
  void ensureScopeLoaded(selectedScope.value, true)
}

function searchFacet(field: FacetSearchField, value: string): void {
  void searchByFacet(field, value, router, selectedScope.value)
}

watch(
  () => route.query.scope,
  () => {
    normalizeScopeQuery()
  },
  { immediate: true }
)

watch(
  selectedScope,
  (scope) => {
    void ensureScopeLoaded(scope)
  },
  { immediate: true }
)

onMounted(() => {
  initializedStore.initialized = true
})

onBeforeUnmount(() => {
  initializedStore.initialized = false
})
</script>

<template>
  <PageTemplate preset="card" width="full">
    <template #content>
      <v-tabs
        :model-value="selectedScope"
        color="primary"
        class="border-b mb-4"
        aria-label="搜索范围"
        @update:model-value="setScope"
      >
        <v-tab value="all" prepend-icon="mdi-image-multiple-outline">图库</v-tab>
        <v-tab value="trashed" prepend-icon="mdi-trash-can-outline">回收站</v-tab>
      </v-tabs>
      <v-progress-linear v-if="currentState.loading" indeterminate color="primary" aria-label="正在加载标签" />
      <v-alert v-if="currentState.error" type="error" variant="tonal" title="标签加载失败">
        <template #append>
          <v-btn variant="text" @click="retryCurrentScope">重试</v-btn>
        </template>
      </v-alert>
      <v-row v-if="currentFacets" density="comfortable">
        <v-col cols="12" lg="4">
          <FacetTable
            value-label="标签"
            :items="currentFacets.tags"
            empty-text="暂无标签"
            @select="searchFacet('tag', $event)"
          />
        </v-col>
        <v-col cols="12" sm="6" lg="4">
          <FacetTable
            value-label="相机品牌"
            :items="currentFacets.makes"
            empty-text="暂无相机品牌"
            @select="searchFacet('make', $event)"
          />
        </v-col>
        <v-col cols="12" sm="6" lg="4">
          <FacetTable
            value-label="相机型号"
            :items="currentFacets.models"
            empty-text="暂无相机型号"
            @select="searchFacet('model', $event)"
          />
        </v-col>
      </v-row>
    </template>
  </PageTemplate>
</template>
