import type { DisplayElement, Row } from '@/type/types'
import { dayHeadingHeight, paddingPixel } from '@/type/constants'
import { clampRowDisplayRatios } from './thumbnailRatio'
import { getArrayValue } from '@utils/getter'

const dayFormat = new Intl.DateTimeFormat('zh-CN', { month: 'long', day: 'numeric' })
const weekday = new Intl.DateTimeFormat('zh-CN', { weekday: 'long' })
const gap = paddingPixel * 2

function dayKey(timestamp?: number): string | undefined {
  if (timestamp === undefined || Math.abs(timestamp) > 8.64e15) return undefined
  return new Date(timestamp).toDateString()
}

// The worker owns all vertical offsets, including headings, so locate and resize
// use the same geometry as the tiles even when batches arrive out of order.
export function layoutGalleryRow(row: Row, width: number, size: number, limitRatio = false): number {
  // Never use a rounded or cropped tile as the source for a subsequent resize.
  for (const item of row.displayElements) {
    item.sourceWidth ??= item.displayWidth
    item.sourceHeight ??= item.displayHeight
    item.displayWidth = item.sourceWidth
    item.displayHeight = item.sourceHeight
  }
  if (limitRatio) row.displayElements = clampRowDisplayRatios(row).displayElements
  const items = row.displayElements
  const headings: NonNullable<Row['headings']> = []
  row.headings = headings
  let top = 0
  let previous = dayKey(row.previousTimestamp)
  let start = 0
  while (start < items.length) {
    const first = getArrayValue(items, start)
    const day = dayKey(first.timestamp)
    if (first.timestamp !== undefined && day !== undefined && previous !== day) {
      const year = new Date(first.timestamp).getFullYear()
      const prefix = year === new Date().getFullYear() ? '' : `${year}年`
      const label = `${prefix}${dayFormat.format(first.timestamp)}\u2002${weekday.format(first.timestamp)}`
      headings.push({ top, label })
      top += dayHeadingHeight
    }
    let end = start + 1
    while (end < items.length && dayKey(items[end]?.timestamp) === day) end++
    const group = items.slice(start, end)
    top = width < 600
      ? layoutSquares(group, width, size, top)
      : layoutJustified(group, width, size, top)
    previous = day
    start = end
  }
  return top
}

function layoutSquares(items: DisplayElement[], width: number, size: number, top: number) {
  const columns = size >= 350 ? 2 : 3
  const side = Math.max(1, Math.floor(width / columns) - gap)
  items.forEach((item, index) => {
    item.displayWidth = side
    item.displayHeight = side
    item.displayTopPixelAccumulated = top + Math.floor(index / columns) * (side + gap)
  })
  return top + Math.ceil(items.length / columns) * (side + gap)
}

function layoutJustified(items: DisplayElement[], width: number, size: number, top: number) {
  const target = Math.min(width / 2, size * 0.8)
  const widths = items.map(item =>
    item.displayWidth && item.displayHeight
      ? target * item.displayWidth / item.displayHeight
      : target
  )
  let start = 0
  for (const count of lineWrap(widths, width)) {
    const end = start + count
    const total = widths.slice(start, end).reduce((sum, value) => sum + value, 0)
    const available = width - count * gap
    // Avoid stretching a sparse day or a single portrait across the viewport.
    const scale = Math.min(available / total, count >= 3 ? 1.75 : 1.2)
    const height = Math.max(1, Math.round(target * scale))
    let used = 0
    let accumulated = 0
    for (let index = start; index < end; index++) {
      const item = getArrayValue(items, index)
      accumulated += getArrayValue(widths, index) * scale
      item.displayWidth = Math.max(1, Math.round(accumulated) - used)
      item.displayHeight = height
      item.displayTopPixelAccumulated = top
      used += item.displayWidth
    }
    top += height + gap
    start = end
  }
  return top
}

/**
 * Wraps elements into lines based on their widths and the window width,
 * minimizing the badness (unused space squared) of each line.
 *
 * @param displayElements - Array of element widths.
 * @param windowWidth - The width of the window/container.
 * @returns An array where each element represents the number of items in a line.
 */
function lineWrap(displayElements: number[], windowWidth: number): number[] {
  const n = displayElements.length
  const minBadness = Array<number>(n + 1).fill(Infinity)
  const breaks = Array<number>(n + 1).fill(0)

  minBadness[0] = 0

  for (let i = 1; i <= n; i++) {
    let currentWidth = 0
    for (let j = i; j > 0; j--) {
      currentWidth += getArrayValue(displayElements, j - 1) + 2 * paddingPixel

      // A slightly wider line can shrink to fit and avoids a ragged last line.
      if (currentWidth > windowWidth * 1.35) break

      const badness = Math.pow(windowWidth - currentWidth, 2)
      if (getArrayValue(minBadness, j - 1) + badness < getArrayValue(minBadness, i)) {
        minBadness[i] = getArrayValue(minBadness, j - 1) + badness
        breaks[i] = j - 1
      }
    }

    // Check if a valid line break was found. If not, start a new line with the current element.
    if (minBadness[i] === Infinity) {
      minBadness[i] = getArrayValue(minBadness, i - 1) + Math.pow(windowWidth - currentWidth, 2)
      breaks[i] = i - 1
    }
  }

  const lineCounts: number[] = []
  let end = n
  while (end > 0) {
    const start = getArrayValue(breaks, end)
    lineCounts.unshift(end - start) // Calculate the number of elements in each line
    end = start
  }

  return lineCounts
}
