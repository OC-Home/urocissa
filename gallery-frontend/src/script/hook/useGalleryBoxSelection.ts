import { computed, onBeforeUnmount, shallowRef, watch, type Ref } from 'vue'
import type { IsolationId } from '@type/types'
import { useCollectionStore } from '@/store/collectionStore'
import { useConfigStore } from '@/store/configStore'
import { usePrefetchStore } from '@/store/prefetchStore'

interface Drag {
  pointerId: number
  host: HTMLElement
  startX: number
  startY: number
  listeners: AbortController
}

const dragThreshold = 5
const tileSelector = '.gallery-tile[data-item-index]'

export function useGalleryBoxSelection(
  container: Ref<HTMLElement | null>,
  effectiveScrollTop: Ref<number>,
  isolationId: IsolationId
) {
  const collection = useCollectionStore(isolationId)
  const config = useConfigStore('mainId')
  const prefetch = usePrefetchStore(isolationId)
  const enabled = computed(() =>
    !config.isMobile && collection.editModeOn && !prefetch.refreshing && prefetch.dataLength > 0
  )
  const boxStyle = shallowRef<{ left: string; top: string; width: string; height: string }>()
  let drag: Drag | undefined

  function cancel(): void {
    drag?.listeners.abort()
    drag = undefined
    boxStyle.value = undefined
  }

  function getBox(active: Drag, event: PointerEvent, viewport: DOMRect) {
    const left = viewport.left + active.host.clientLeft
    const top = viewport.top + active.host.clientTop
    const right = left + active.host.clientWidth
    const bottom = top + active.host.clientHeight
    const clampX = (x: number) => Math.max(left, Math.min(right, x))
    const clampY = (y: number) => Math.max(top, Math.min(bottom, y))
    const startX = clampX(active.startX)
    const startY = clampY(active.startY)
    const endX = clampX(event.clientX)
    const endY = clampY(event.clientY)
    return new DOMRect(
      Math.min(startX, endX),
      Math.min(startY, endY),
      Math.abs(endX - startX),
      Math.abs(endY - startY)
    )
  }

  function move(event: PointerEvent): void {
    if (drag?.pointerId !== event.pointerId) return
    if ((event.buttons & 1) === 0) {
      cancel()
      return
    }
    if (boxStyle.value === undefined) {
      if (Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < dragThreshold) return
      // Capture only after a drag starts so ordinary tile clicks keep their original target.
      drag.host.setPointerCapture(event.pointerId)
    }
    const viewport = drag.host.getBoundingClientRect()
    const box = getBox(drag, event, viewport)
    boxStyle.value = {
      left: `${box.left - viewport.left + drag.host.offsetLeft}px`,
      top: `${box.top - viewport.top + drag.host.offsetTop}px`,
      width: `${box.width}px`,
      height: `${box.height}px`
    }
  }

  function finish(event: PointerEvent): void {
    if (drag?.pointerId !== event.pointerId) return
    const active = drag
    const box = boxStyle.value === undefined ? null : getBox(active, event, active.host.getBoundingClientRect())
    cancel()
    if (box === null || box.width === 0 || box.height === 0) return

    // Virtualized tiles are already projected into their on-screen positions.
    for (const tile of active.host.querySelectorAll<HTMLElement>(tileSelector)) {
      const rect = tile.getBoundingClientRect()
      if (rect.right <= box.left || rect.left >= box.right ||
          rect.bottom <= box.top || rect.top >= box.bottom) continue
      const index = Number(tile.dataset.itemIndex)
      if (!Number.isInteger(index) || index < 0 || index >= prefetch.dataLength) continue
      collection.addApi(index)
      collection.lastClick = index
    }
  }

  function cancelPointer(event: PointerEvent): void {
    if (drag?.pointerId === event.pointerId) cancel()
  }

  function cancelOnEscape(event: KeyboardEvent): void {
    if (event.key !== 'Escape' || boxStyle.value === undefined) return
    event.preventDefault()
    event.stopPropagation()
    cancel()
  }

  function start(event: PointerEvent): void {
    const host = container.value
    if (!enabled.value || host === null || drag !== undefined ||
        event.pointerType !== 'mouse' || event.button !== 0 || !(event.target instanceof Element)) return
    if (event.target.closest('button, a, input, select, textarea, [contenteditable], [data-testid="select-item"]')) return

    const listeners = new AbortController()
    drag = { host, pointerId: event.pointerId, startX: event.clientX, startY: event.clientY, listeners }
    const options = { signal: listeners.signal, capture: true }
    window.addEventListener('pointermove', move, options)
    window.addEventListener('pointerup', finish, options)
    window.addEventListener('pointercancel', cancelPointer, options)
    window.addEventListener('lostpointercapture', cancelPointer, options)
    window.addEventListener('keydown', cancelOnEscape, options)
    window.addEventListener('blur', cancel, options)
    window.addEventListener('resize', cancel, options)
  }

  watch([enabled, effectiveScrollTop, () => prefetch.snapshotRevision], cancel, { flush: 'sync' })
  onBeforeUnmount(cancel)

  return { boxStyle, start }
}
