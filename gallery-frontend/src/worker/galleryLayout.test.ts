import { describe, expect, it } from 'vitest'
import { rowSchema } from '@/type/schemas'
import { dayHeadingHeight } from '@/type/constants'
import { layoutGalleryRow } from './galleryLayout'

function makeRow(timestamps: (number | undefined)[], previousTimestamp?: number) {
  return rowSchema.parse({
    rowIndex: 0, start: 0, end: timestamps.length - 1, previousTimestamp,
    displayElements: timestamps.map(timestamp => ({ timestamp, displayWidth: 800, displayHeight: 600 }))
  })
}

describe('gallery layout', () => {
  it('groups by local calendar day and suppresses a repeated heading across batches', () => {
    const midnight = new Date(2025, 11, 22).getTime()
    const row = makeRow([midnight, midnight - 1, midnight - 2], midnight + 1)
    const height = layoutGalleryRow(row, 390, 250)
    expect(row.headings).toHaveLength(1)
    expect(row.headings?.[0]?.top).toBe(130)
    expect(row.headings?.[0]?.label).toContain('12月21日')
    expect(row.displayElements.map(item => item.displayTopPixelAccumulated)).toEqual([
      0, 130 + dayHeadingHeight, 130 + dayHeadingHeight
    ])
    expect(height).toBe(260 + dayHeadingHeight)
  })

  it('supports timestamps at or before the epoch', () => {
    const row = makeRow([0, -86400000])
    layoutGalleryRow(row, 390, 250)
    expect(row.headings).toHaveLength(2)
  })

  it.each([[250, 3], [350, 2]])('uses square tiles on narrow layouts at size %i', (size, columns) => {
    const row = makeRow([undefined, undefined, undefined, undefined])
    const height = layoutGalleryRow(row, 390, size)
    expect(row.headings).toEqual([])
    expect(row.displayElements[columns]?.displayTopPixelAccumulated).toBe(390 / columns)
    expect(height).toBe(2 * 390 / columns)
    expect(row.displayElements.every(item => item.displayWidth === item.displayHeight)).toBe(true)
  })

  it('keeps a sparse day compact and fits extreme panoramas in the available space', () => {
    const row = makeRow([0, 86400000])
    const panorama = row.displayElements[1]
    if (!panorama) throw new Error('missing panorama')
    panorama.displayWidth = 12000
    layoutGalleryRow(row, 1200, 250)
    expect(row.displayElements[0]?.displayWidth).toBeLessThan(600)
    expect(panorama.displayWidth).toBeLessThanOrEqual(1196)
    expect(panorama.displayHeight).toBeGreaterThan(0)
  })
})
