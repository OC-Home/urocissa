import axios from 'axios'
import { isEqual } from 'lodash'
import { markRaw, nextTick, onScopeDispose, type Ref } from 'vue'
import { z } from 'zod'
import { batchNumber, fixedBigRowHeight, layoutBatchNumber } from '@/type/constants'
import { databaseTimestampSchema, rowSchema } from '@/type/schemas'
import type { IsolationId, PrefetchReturn, Row } from '@/type/types'
import { useCollectionStore } from '@/store/collectionStore'
import { useConstStore } from '@/store/constStore'
import { useDataStore } from '@/store/dataStore'
import { useImgStore } from '@/store/imgStore'
import { useLocationStore } from '@/store/locationStore'
import { useOffsetStore } from '@/store/offsetStore'
import { useOptimisticStore } from '@/store/optimisticUpateStore'
import { usePrefetchStore } from '@/store/prefetchStore'
import { useQueueStore } from '@/store/queueStore'
import { useRowStore } from '@/store/rowStore'
import { useScrollTopStore } from '@/store/scrollTopStore'
import { useScrollbarStore } from '@/store/scrollbarStore'
import { useTokenStore } from '@/store/tokenStore'
import { useWorkerStore } from '@/store/workerStore'
import { enrichWithThumbhash } from '@/script/utils/createData'
import {
  readJwtExpiration,
  registerHashTokenExpiration,
  resetHashTokenExpirations
} from '@/script/utils/hashTokenExpiryRegistry'
import { clearOwnedObjectUrls, setOwnedObjectUrl } from '@/script/utils/objectUrlRegistry'
import { captureGalleryTransition } from '@/script/utils/galleryMutationTransition'
import { layoutGalleryRow } from '@/worker/galleryLayout'

const dataRangeSchema = z.array(databaseTimestampSchema)

export function useGalleryMutation(
  isolationId: IsolationId,
  container: Readonly<Ref<HTMLElement | null>>,
  scrollTop: Readonly<Ref<number>>,
  synchronizePosition: () => Promise<void>
) {
  const collection = useCollectionStore(isolationId)
  const settings = useConstStore('mainId')
  const data = useDataStore(isolationId)
  const images = useImgStore(isolationId)
  const location = useLocationStore(isolationId)
  const offsets = useOffsetStore(isolationId)
  const optimistic = useOptimisticStore(isolationId)
  const prefetch = usePrefetchStore(isolationId)
  const queue = useQueueStore(isolationId)
  const rows = useRowStore(isolationId)
  const position = useScrollTopStore(isolationId)
  const scrollbar = useScrollbarStore(isolationId)
  const tokens = useTokenStore(isolationId)
  const workers = useWorkerStore(isolationId)
  let anchorIndex = 0
  let cancelTransition: (() => void) | undefined

  function clearTransition() {
    cancelTransition?.()
    cancelTransition = undefined
  }

  onScopeDispose(clearTransition)

  function getMutationAnchor(): string | null {
    anchorIndex = scrollTop.value <= 1 ? 0 : location.locationIndex
    return scrollTop.value <= 1 ? null : data.data.get(anchorIndex)?.id ?? null
  }

  async function prepareMutation(result: PrefetchReturn, anchor: string | null, signal: AbortSignal) {
    const { timestamp, dataLength, locateTo } = result.prefetch
    const rowCount = Math.ceil(dataLength / layoutBatchNumber)
    const shift = anchor !== null && locateTo !== null ? locateTo - anchorIndex : 0
    const estimateIndex = (index: number) => Math.max(0, Math.min(index + shift, dataLength - 1))
    const oldIndex = scrollTop.value <= 1 ? 0 : location.locationIndex
    const targetIndex = estimateIndex(oldIndex)
    const targetRow = Math.floor(targetIndex / layoutBatchNumber)
    const viewportBottom = scrollTop.value + (container.value?.clientHeight ?? 0)
    const visibleBatchCount = [...rows.lastVisibleRow.values()].filter((row) => {
      const top = row.topPixelAccumulated + row.offset
      return top < viewportBottom && top + row.rowHeight > scrollTop.value
    }).length
    const rowStart = Math.max(0, targetRow - 1)
    const rowEnd = Math.min(rowCount, targetRow + Math.max(2, visibleBatchCount + 1))
    const start = rowStart * layoutBatchNumber
    const end = Math.min(dataLength, rowEnd * layoutBatchNumber)
    const config = {
      headers: { Authorization: `Bearer ${result.token}` },
      signal,
      timeout: 15_000
    }
    const [rowResponses, dataResponse] = await Promise.all([
      Promise.all(Array.from({ length: rowEnd - rowStart }, (_, offset) =>
        axios.get<unknown>('/get/get-rows', {
          ...config,
          params: { index: rowStart + offset, timestamp, timeline: prefetch.groupByDay }
        })
      )),
      start < end
        ? axios.get<unknown>('/get/get-data', { ...config, params: { timestamp, start, end } })
        : null
    ])
    const nextRows = rowResponses.map(({ data }) => rowSchema.parse(data))
    const records = dataResponse === null ? [] : dataRangeSchema.parse(dataResponse.data)
    if (records.length !== end - start) throw new Error('Incomplete gallery metadata range')
    const nextData = records.map(({ abstractData, timestamp, token }, offset) => ({
      index: start + offset,
      data: enrichWithThumbhash({ ...abstractData, timestamp }),
      token
    }))
    const nextIndices = new Map(nextData.map(({ index, data }) => [data.id, index]))

    return () => {
      const element = container.value
      clearTransition()
      const currentTop = scrollTop.value
      const currentIndex = location.locationIndex
      const previousRows = rows.rowData
      const transition = element === null ? undefined : captureGalleryTransition(element, nextIndices)
      cancelTransition = () => { transition?.cancel() }
      const nextThumbnails = new Map<number, string>()
      const nextOriginals = new Map<number, string>()
      for (const { index, data: item } of nextData) {
        const priorIndex = data.hashMapData.get(item.id)
        if (priorIndex === undefined) continue
        const priorItem = data.data.get(priorIndex)
        if (priorItem?.cacheVersion !== item.cacheVersion ||
          (priorItem.type === 'album' && item.type === 'album' && priorItem.cover !== item.cover)) continue
        const thumbnail = images.imgUrl.get(priorIndex)
        const original = images.imgOriginal.get(priorIndex)
        if (thumbnail !== undefined) setOwnedObjectUrl(nextThumbnails, index, thumbnail)
        if (original !== undefined) setOwnedObjectUrl(nextOriginals, index, original)
      }

      const nextOffsets = new Map<number, number>()
      const laidOutRows = new Map<number, Row>()
      let accumulated = 0
      for (const row of nextRows) {
        row.topPixelAccumulated = row.rowIndex * fixedBigRowHeight
        row.rowHeight = layoutGalleryRow(row, prefetch.windowWidth, settings.subRowHeightScale, settings.limitRatio)
        row.offset = accumulated
        markRaw(row.displayElements)
        const delta = row.rowHeight - fixedBigRowHeight
        nextOffsets.set(row.rowIndex, delta)
        accumulated += delta
        const previous = previousRows.get(row.rowIndex)
        laidOutRows.set(row.rowIndex, previous !== undefined && isEqual(previous, row) ? previous : row)
      }

      const newTop = resolveMutationScrollTop(
        currentTop, currentIndex, estimateIndex(currentIndex),
        previousRows, laidOutRows, data.data, nextIndices
      )

      queue.clearAll()
      tokens.hashTokenMap.clear()
      resetHashTokenExpirations(isolationId)
      optimistic.clearAll()
      collection.clearSelection()
      location.clearAll()
      scrollbar.clearAll()
      for (const [index, item] of data.data) {
        const nextIndex = nextIndices.get(item.id)
        if (nextIndex === undefined) data.hashMapData.delete(item.id)
        if (nextIndex !== index) data.data.delete(index)
      }
      for (const batch of data.batchFetched.keys()) {
        if (batch * batchNumber < start || batch * batchNumber >= end) {
          data.batchFetched.delete(batch)
        }
      }
      for (const { index, data: item, token } of nextData) {
        if (!isEqual(data.data.get(index), item)) data.data.set(index, item)
        data.hashMapData.set(item.id, index)
        data.batchFetched.set(Math.floor(index / batchNumber), true)
        const hash = item.type === 'album' ? item.cover : item.id
        if (hash !== null) {
          tokens.hashTokenMap.set(hash, token)
          registerHashTokenExpiration(isolationId, hash, readJwtExpiration(token))
        }
      }
      clearOwnedObjectUrls(images.imgUrl)
      clearOwnedObjectUrls(images.imgOriginal)
      images.imgUrl = markRaw(nextThumbnails)
      images.imgOriginal = nextOriginals
      rows.rowData = laidOutRows
      rows.lastVisibleRow.clear()
      rows.firstRowFetched = laidOutRows.size > 0
      offsets.offset = nextOffsets
      offsets.accumulatedAll = accumulated
      for (const index of laidOutRows.keys()) queue.row.add(index)
      if (laidOutRows.size > 0 && workers.worker === null) workers.initializeWorker(isolationId)
      prefetch.totalHeight = prefetch.totalHeightOriginal + accumulated
      position.scrollTop = newTop
      void synchronizePosition().then(nextTick).then(() => {
        if (signal.aborted) transition?.cancel()
        else transition?.play()
      }).catch((error: unknown) => {
        transition?.cancel()
        console.error('Gallery viewport synchronization failed', error)
      })
    }
  }

  return { getMutationAnchor, prepareMutation, clearTransition }
}

export function resolveMutationScrollTop(
  scrollTop: number,
  oldIndex: number,
  targetIndex: number,
  previousRows: ReadonlyMap<number, Row>,
  nextRows: ReadonlyMap<number, Row>,
  previousData: ReadonlyMap<number, { id: string }>,
  nextIndices: ReadonlyMap<string, number>
): number {
  if (scrollTop <= 1 || nextRows.size === 0) return 0

  function tileTop(rows: ReadonlyMap<number, Row>, index: number): number | undefined {
    const row = rows.get(Math.floor(index / layoutBatchNumber))
    const item = row?.displayElements[index - row.start]
    if (row === undefined || item === undefined) return undefined
    return row.topPixelAccumulated + row.offset + item.displayTopPixelAccumulated
  }

  const firstRow = Math.floor(oldIndex / layoutBatchNumber)
  const start = Math.max(0, firstRow - 1) * layoutBatchNumber
  const end = (firstRow + 2) * layoutBatchNumber
  // Search outward from the first visible item, preferring the following item on ties.
  for (let distance = 0; distance < end - start; distance += 1) {
    for (const old of distance === 0 ? [oldIndex] : [oldIndex + distance, oldIndex - distance]) {
      if (old < start || old >= end) continue
      const id = previousData.get(old)?.id
      const next = id === undefined ? undefined : nextIndices.get(id)
      const before = tileTop(previousRows, old)
      const after = next === undefined ? undefined : tileTop(nextRows, next)
      if (before !== undefined && after !== undefined) return Math.max(0, scrollTop + after - before)
    }
  }

  return tileTop(nextRows, targetIndex) ?? Math.floor(targetIndex / layoutBatchNumber) * fixedBigRowHeight
}
