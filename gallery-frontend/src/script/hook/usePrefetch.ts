
import { watchDebounced } from '@vueuse/core'
import { computed, onScopeDispose, watch, type Ref, type WatchSource } from 'vue'
import { IsolationId, PrefetchReturn } from '@type/types'
import { prefetch } from '@/api/fetchPrefetch'
import { useConfigStore } from '@/store/configStore'
import { usePrefetchStore } from '@/store/prefetchStore'
import type { LocateResolution } from '@/store/prefetchStore'
import { useInitializedStore } from '@/store/initializedStore'
import { useSearchFacetStore } from '@/store/searchFacetStore'
import { useAlbumStore } from '@/store/albumStore'
import { fetchScrollbar } from '@/api/fetchScrollbar'
import { useShareStore } from '@/store/shareStore'
import { useTokenStore } from '@/store/tokenStore'
import { RouteLocationNormalizedLoadedGeneric } from 'vue-router'
import type { GallerySortOrder } from '@type/types'
import { parseGallerySortOrder } from '@/script/utils/gallerySort'
import { consumeInitialMainLocateOverride } from '@/route/initialRouteLocate'
import { useMessageStore } from '@/store/messageStore'

interface UsePrefetchOptions {
  onRequestStart?: () => void
  beforeSnapshotChange?: () => void
  reloadTrigger?: Readonly<Ref<unknown>>
  mutationTrigger?: Readonly<Ref<number>>
  getMutationAnchor?: () => string | null
  prepareMutation?: (
    result: PrefetchReturn,
    anchor: string | null,
    signal: AbortSignal
  ) => Promise<() => void>
}

export function usePrefetch(
  filterJsonString: Readonly<Ref<string | null>>,
  windowWidth: Ref<number>,
  route: RouteLocationNormalizedLoadedGeneric,
  isolationId: IsolationId,
  options: UsePrefetchOptions = {}
) {
  const queryAppliesToCollection = computed(
    () =>
      (isolationId === 'subId' && route.meta.level >= 3) ||
      (isolationId === 'mainId' && route.meta.level < 3)
  )
  const query = computed((previous?: {
    baseName: string
    priority: string
    sort: GallerySortOrder
    locate: string | null
  }) => {
    const baseName = route.meta.baseName
    if (queryAppliesToCollection.value) {
      return {
        baseName,
        priority: typeof route.query.priority_id === 'string' ? route.query.priority_id : '',
        sort: parseGallerySortOrder(route.query.sort),
        locate: typeof route.query.locate === 'string' ? route.query.locate : null
      }
    }
    // The parent gallery stays mounted while the reader owns these query keys.
    if (previous?.baseName === baseName) return previous
    return { baseName, priority: '', sort: 'descending', locate: null } as const
  })

  // Watch the values that define the collection request, not an aggregate
  // object. Vue compares multi-source watch values individually, so moving
  // between nested route levels cannot reload an unchanged collection.
  const requestSources: [
    WatchSource<boolean>,
    WatchSource<string | null>,
    WatchSource<string>,
    WatchSource<GallerySortOrder>,
    WatchSource<string | null>,
    WatchSource<unknown>,
    WatchSource<number | undefined>
  ] = [
    () => windowWidth.value > 0,
    () => filterJsonString.value,
    () => query.value.priority,
    () => query.value.sort,
    () => query.value.locate,
    () => options.reloadTrigger?.value,
    () => options.mutationTrigger?.value
  ]

  let generation = 0
  let disposed = false
  let mutationRequest: AbortController | undefined
  let committedRequest: readonly unknown[] | undefined
  let committedRandomSeed: number | undefined
  const stopGenerationWatcher = watch(
    requestSources,
    () => {
      generation += 1
      mutationRequest?.abort()
    },
    { flush: 'sync' }
  )

  const stopWatcher = watchDebounced(
    requestSources,
    async (sources) => {
      const [widthReady, currentFilter, currentPriorityId, currentSortOrder, currentQueryLocate] = sources
      if (widthReady) {
        const requestGeneration = generation
        const store = usePrefetchStore(isolationId)
        const isCurrent = () => !disposed && requestGeneration === generation
        const incremental = options.prepareMutation !== undefined &&
          store.timestamp !== null && !store.loadFailed &&
          committedRequest !== undefined &&
          sources.slice(1, -1).every((value, index) => value === committedRequest?.[index + 1]) &&
          sources[6] !== committedRequest[6]

        if (incremental && options.prepareMutation) {
          const request = new AbortController()
          mutationRequest = request
          store.refreshing = true
          try {
            const anchor = options.getMutationAnchor?.() ?? null
            const result = await prefetch(
              currentFilter, currentPriorityId, currentSortOrder, anchor,
              { signal: request.signal, randomSeed: committedRandomSeed }
            )
            if (!isCurrent()) return
            const apply = await options.prepareMutation(result, anchor, request.signal)
            if (!isCurrent()) return
            syncStoreFromPrefetch(result, isolationId, null, true)
            apply()
            store.updateFetchRowTrigger = !store.updateFetchRowTrigger
            committedRequest = sources
            void fetchScrollbar(isolationId).catch((error: unknown) => {
              console.error('Gallery scrollbar refresh failed', error)
            })
          } catch (error) {
            if (isCurrent()) {
              useMessageStore('mainId').error('相册已更新，但图库同步失败。')
              console.error('Gallery mutation refresh failed', error)
            }
          } finally {
            if (mutationRequest === request) mutationRequest = undefined
            if (isCurrent()) store.refreshing = false
          }
          return
        }

        let locate: string | null = null

        // add locate to query string if user enter view page directly
        const initialMainLocate =
          isolationId === 'mainId' ? consumeInitialMainLocateOverride() : null

        if (initialMainLocate !== null) {
          locate = initialMainLocate
        } else if (
          isolationId === 'subId' &&
          route.meta.level === 4 &&
          typeof route.params.subhash === 'string'
        ) {
          locate = route.params.subhash
        } else if (isolationId === 'mainId' && typeof route.params.hash === 'string') {
          locate = route.params.hash
        } else if (currentQueryLocate !== null) {
          locate = currentQueryLocate
        }

        store.locateResolution = null
        options.onRequestStart?.()
        store.refreshing = true
        const randomSeed = currentSortOrder === 'random' && options.prepareMutation !== undefined
          ? Math.trunc(Math.random() * 2 ** 32)
          : undefined
        try {
          await Promise.all([
            processConfigChain(isolationId),
            processPrefetchChain(
              currentFilter,
              currentPriorityId,
              currentSortOrder,
              locate,
              isolationId,
              route,
              isCurrent,
              options.beforeSnapshotChange,
              randomSeed
            )
          ])
          if (isCurrent()) {
            committedRequest = sources
            committedRandomSeed = randomSeed
          }
        } catch (error) {
          if (isCurrent()) {
            options.beforeSnapshotChange?.()
            store.loadFailed = true
            console.error('Gallery refresh failed', error)
          }
        } finally {
          if (isCurrent()) store.refreshing = false
        }
      }
    },
    { immediate: true, debounce: 75, maxWait: 1000 }
  )

  onScopeDispose(() => {
    disposed = true
    generation += 1
    mutationRequest?.abort()
    stopGenerationWatcher()
    stopWatcher()
  })
}

/**
 * Chain 1: Handles Configuration fetching.
 * Independent of prefetch data.
 */
async function processConfigChain(isolationId: IsolationId) {
  const configStore = useConfigStore(isolationId)
  await configStore.fetchConfig()
}

/**
 * Chain 2: Handles Data Prefetching and dependent sequential operations.
 * Flow: Prefetch API -> Sync Store (Token) -> Scrollbar API (needs token) -> Final Trigger
 */
async function processPrefetchChain(
  filterJsonString: string | null,
  priorityId: string,
  sortOrder: GallerySortOrder,
  locate: string | null,
  isolationId: IsolationId,
  route: RouteLocationNormalizedLoadedGeneric,
  isCurrent: () => boolean,
  beforeSnapshotChange?: () => void,
  randomSeed?: number
) {
  // 1. Fetch main data (Critical step)
  const prefetchReturn = randomSeed === undefined
    ? await prefetch(filterJsonString, priorityId, sortOrder, locate)
    : await prefetch(filterJsonString, priorityId, sortOrder, locate, { randomSeed })

  // Query-only navigations can start a newer request without unmounting the
  // reader. Never let an older response replace that newer snapshot.
  if (!isCurrent()) return

  const prefetchStore = usePrefetchStore(isolationId)
  prefetchStore.loadFailed = false
  const groupByDay = sortOrder !== 'random' && isolationId === 'mainId' &&
    route.meta.baseName !== 'share' && route.meta.baseName !== 'albums'

  // Preserve the mounted tiles and measured offsets for a renewed, identical
  // snapshot. A locate request still needs its own scroll initialization.
  if (beforeSnapshotChange && locate === null &&
      prefetchStore.timestamp === prefetchReturn.prefetch.timestamp &&
      prefetchStore.dataLength === prefetchReturn.prefetch.dataLength &&
      prefetchStore.groupByDay === groupByDay) {
    useTokenStore(isolationId).timestampToken = prefetchReturn.token
    return
  }

  beforeSnapshotChange?.()
  const locateResolution: LocateResolution | null =
    locate === null
      ? null
      : {
          requestedId: locate,
          index: prefetchReturn.prefetch.locateTo
        }
  syncStoreFromPrefetch(prefetchReturn, isolationId, locateResolution)

  // Rows can render as soon as the snapshot and token exist.
  prefetchStore.groupByDay = groupByDay
  prefetchStore.updateFetchRowTrigger = !prefetchStore.updateFetchRowTrigger

  // 3. Fetch dependent resources (Scrollbar, Tags, Albums) in the background.
  // fetchScrollbar MUST run after syncStoreFromPrefetch because it needs the new Token.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const dependentPromises: Promise<any>[] = []

  dependentPromises.push(fetchScrollbar(isolationId))

  if (route.meta.baseName !== 'share') {
    const searchFacetStore = useSearchFacetStore()
    if (!searchFacetStore.fetched) {
      dependentPromises.push(searchFacetStore.fetchFacets())
    }

    const albumStore = useAlbumStore('mainId')
    if (!albumStore.fetched) {
      dependentPromises.push(albumStore.fetchAlbums())
    }
  }

  void Promise.allSettled(dependentPromises)
}

/**
 * Helper to update stores with data from prefetch response.
 */
function syncStoreFromPrefetch(
  prefetchReturn: PrefetchReturn,
  isolationId: IsolationId,
  locateResolution: LocateResolution | null,
  incremental = false
) {
  const prefetchStore = usePrefetchStore(isolationId)
  const initializedStore = useInitializedStore(isolationId)
  const tokenStore = useTokenStore(isolationId)
  const shareStore = useShareStore('mainId')

  const { prefetch, token, resolvedShare } = prefetchReturn

  shareStore.resolvedShare = resolvedShare
  prefetchStore.timestamp = prefetch.timestamp
  prefetchStore.snapshotRevision += 1
  if (!incremental) prefetchStore.renderRevision += 1

  prefetchStore.updateVisibleRowTrigger = !prefetchStore.updateVisibleRowTrigger
  prefetchStore.calculateLength(prefetch.dataLength)
  prefetchStore.locateResolution = locateResolution
  prefetchStore.locateTo = incremental ? null : prefetch.locateTo
  tokenStore.timestampToken = token

  initializedStore.initialized = true
}
