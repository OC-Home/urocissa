import { markRaw } from 'vue'
import type { Row } from '@/type/types'
import { fixedBigRowHeight, layoutBatchNumber } from '@/type/constants'
import { layoutGalleryRow } from '@/worker/galleryLayout'

interface ResizeOptions {
  rows: ReadonlyMap<number, Row>
  visible: Iterable<number>
  index: number
  scrollTop: number
  width: number
  size: number
  limitRatio: boolean
}

// Reflow only the mounted batches and their immediate neighbors. Distant
// batches can be laid out lazily from the worker's original snapshot.
export function resizeGallery(options: ResizeOptions) {
  const { rows, visible, index, scrollTop, width, size, limitRatio } = options
  const anchor = Math.floor(index / layoutBatchNumber)
  const retained = new Set<number>()
  for (const i of [anchor, ...visible]) {
    retained.add(i - 1)
    retained.add(i)
    retained.add(i + 1)
  }
  const nextRows = new Map<number, Row>()
  const offsets = new Map<number, number>()
  let accumulated = 0
  let top = anchor * fixedBigRowHeight

  for (const i of [...retained].sort((a, b) => a - b)) {
    const previous = rows.get(i)
    if (!previous) continue

    const row = {
      ...previous,
      offset: accumulated,
      displayElements: previous.displayElements.map(item => ({ ...item }))
    }
    row.rowHeight = layoutGalleryRow(row, width, size, limitRatio)
    markRaw(row.displayElements)
    nextRows.set(i, row)
    const delta = row.rowHeight - fixedBigRowHeight
    offsets.set(i, delta)
    accumulated += delta

    if (i === anchor) {
      const position = index - row.start
      const oldItem = previous.displayElements[position]
      const newItem = row.displayElements[position]
      const oldTop = previous.topPixelAccumulated + previous.offset
      const relative = scrollTop - oldTop - (oldItem?.displayTopPixelAccumulated ?? 0)
      const distance = Math.min(relative, Math.max(0, (newItem?.displayHeight ?? 1) - 1))
      top = row.topPixelAccumulated + row.offset +
        Math.max(0, (newItem?.displayTopPixelAccumulated ?? 0) + distance)
    }
  }
  return { rows: nextRows, offsets, accumulated, top, anchor }
}
