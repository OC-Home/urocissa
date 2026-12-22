import { describe, expect, it } from 'vitest'
import { fixedBigRowHeight, layoutBatchNumber } from '@/type/constants'
import { rowSchema } from '@/type/schemas'
import { layoutGalleryRow } from '@/worker/galleryLayout'
import { resizeGallery } from './resizeGallery'

function createRow(rowIndex: number) {
  const start = rowIndex * layoutBatchNumber
  const row = rowSchema.parse({
    rowIndex, start, end: start + layoutBatchNumber - 1,
    topPixelAccumulated: rowIndex * fixedBigRowHeight,
    displayElements: Array.from({ length: layoutBatchNumber }, (_, i) => ({
      displayWidth: i === 0 ? 1200 : 430, displayHeight: 300, timestamp: 0
    }))
  })
  row.rowHeight = layoutGalleryRow(row, 390, 250)
  return row
}

describe('incremental gallery resize', () => {
  it('retains the visible item position, rebuilds offsets and skips distant rows', () => {
    const row = createRow(15)
    const index = row.start + 6
    const top = row.topPixelAccumulated + (row.displayElements[6]?.displayTopPixelAccumulated ?? 0)
    const result = resizeGallery({
      rows: new Map([[0, createRow(0)], [14, createRow(14)], [15, row], [16, createRow(16)]]),
      visible: [15], index, scrollTop: top + 10, width: 390, size: 400, limitRatio: false
    })
    expect([...result.rows.keys()]).toEqual([14, 15, 16])
    const resized = result.rows.get(15)
    if (!resized) throw new Error('missing anchor row')
    expect(resized.offset).toBe(result.offsets.get(14))
    expect(result.top - resized.topPixelAccumulated - resized.offset)
      .toBe((resized.displayElements[6]?.displayTopPixelAccumulated ?? 0) + 10)
    expect(resized.displayElements[0]?.displayWidth).toBe(191)
    expect(row.displayElements[0]?.displayWidth).toBe(126)
    expect(result.accumulated).toBe([...result.offsets.values()].reduce((a, b) => a + b, 0))
  })

  it('keeps original aspect ratios through crops and mobile layouts', () => {
    const row = createRow(0)
    layoutGalleryRow(row, 1200, 280, true)
    layoutGalleryRow(row, 390, 250)
    layoutGalleryRow(row, 1200, 280)
    const direct = createRow(0)
    layoutGalleryRow(direct, 1200, 280)
    expect(row.displayElements).toEqual(direct.displayElements)
    const wide = row.displayElements[0]
    if (!wide) throw new Error('missing panorama')
    expect(wide.displayWidth / wide.displayHeight).toBeCloseTo(4, 1)
  })
})
