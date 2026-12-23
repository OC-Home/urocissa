import { fixedBigRowHeight, layoutBatchNumber } from '@/type/constants'
import { IsolationId } from '@type/types'
import { defineStore } from 'pinia'

export interface LocateResolution {
  requestedId: string
  index: number | null
}

export const usePrefetchStore = (isolationId: IsolationId) =>
  defineStore('prefetchStore' + isolationId, {
    state: (): {
      snapshotRevision: number
      renderRevision: number
      refreshing: boolean
      loadFailed: boolean
      groupByDay: boolean
      windowWidth: number
      timestamp: number | null
      totalHeight: number
      totalHeightOriginal: number
      dataLength: number // length of all photos
      rowLength: number // length of all photo batches
      locateTo: number | null
      locateResolution: LocateResolution | null
      updateVisibleRowTrigger: boolean
      updateFetchRowTrigger: boolean
    } => ({
      snapshotRevision: 0,
      renderRevision: 0,
      refreshing: false,
      loadFailed: false,
      groupByDay: false,
      windowWidth: 0,
      timestamp: null,
      totalHeight: 0,
      totalHeightOriginal: 0,
      dataLength: 0,
      rowLength: 0,
      locateTo: null,
      locateResolution: null,
      updateVisibleRowTrigger: false,
      updateFetchRowTrigger: false
    }),
    actions: {
      calculateLength(dataLength: number) {
        this.dataLength = dataLength
        this.rowLength = Math.ceil(dataLength / layoutBatchNumber)
        this.totalHeight = Math.ceil(dataLength / layoutBatchNumber) * fixedBigRowHeight
        this.totalHeightOriginal = this.totalHeight
      },
      clearAll() {
        this.refreshing = false
        this.loadFailed = false
        this.groupByDay = false
        this.rowLength = 0
        this.timestamp = null
        this.totalHeight = 0
        this.totalHeightOriginal = 0
        this.dataLength = 0
        this.locateTo = null
        this.locateResolution = null
        this.updateVisibleRowTrigger = !this.updateVisibleRowTrigger
      },
      clearForResize() {
        this.totalHeight = Math.ceil(this.dataLength / layoutBatchNumber) * fixedBigRowHeight
        this.totalHeightOriginal = this.totalHeight
        this.updateVisibleRowTrigger = !this.updateVisibleRowTrigger
      }
    }
  })()
