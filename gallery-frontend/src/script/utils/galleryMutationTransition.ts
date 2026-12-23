import { releaseObjectUrl, retainObjectUrl } from './objectUrlRegistry'

const timing: KeyframeAnimationOptions = { duration: 200, easing: 'ease-out' }

function visibleTiles(container: HTMLElement, bounds: DOMRect) {
  const tiles = new Map<string, { element: HTMLElement; rect: DOMRect }>()
  for (const element of container.querySelectorAll<HTMLElement>('.gallery-tile[data-resource-id]')) {
    const id = element.dataset.resourceId
    if (id === undefined || id === '') continue
    const rect = element.getBoundingClientRect()
    if (rect.bottom > bounds.top && rect.top < bounds.bottom) tiles.set(id, { element, rect })
  }
  return tiles
}

export function captureGalleryTransition(
  container: HTMLElement,
  nextIndices: ReadonlyMap<string, number>
) {
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return undefined

  const before = visibleTiles(container, container.getBoundingClientRect())
  const exits = new Map<string, { clone: HTMLElement; rect: DOMRect; cleanup: () => void }>()
  for (const [id, { element, rect }] of before) {
    if (nextIndices.has(id)) continue
    const clone = element.cloneNode(true) as HTMLElement
    const source = element.querySelector('img')?.currentSrc
    const url = source?.startsWith('blob:') === true ? source : undefined
    if (url !== undefined) retainObjectUrl(url)
    exits.set(id, { clone, rect, cleanup: () => {
      clone.remove()
      if (url !== undefined) releaseObjectUrl(url)
    } })
  }

  const animations = new Set<Animation>()
  let cancelled = false
  function disposeExit(id: string) {
    exits.get(id)?.cleanup()
    exits.delete(id)
  }

  function animate(element: HTMLElement, frames: Keyframe[], onFinish?: () => void) {
    const animation = element.animate(frames, timing)
    animations.add(animation)
    const finish = () => {
      animations.delete(animation)
      onFinish?.()
    }
    void animation.finished.then(finish, finish)
  }

  return {
    play() {
      if (cancelled || !container.isConnected) return
      const bounds = container.getBoundingClientRect()
      for (const [id, { element, rect }] of visibleTiles(container, bounds)) {
        const previous = before.get(id)?.rect
        if (previous === undefined) {
          animate(element, [{ opacity: 0 }, { opacity: 1 }])
        } else {
          const x = previous.left - rect.left
          const y = previous.top - rect.top
          if (Math.abs(x) > 1 || Math.abs(y) > 1) {
            animate(element, [{ transform: `translate(${x}px, ${y}px)` }, { transform: 'none' }])
          }
        }
      }
      for (const [id, { clone, rect }] of exits) {
        clone.removeAttribute('data-testid')
        clone.removeAttribute('data-resource-id')
        clone.querySelectorAll('[data-testid]').forEach((child) => {
          child.removeAttribute('data-testid')
        })
        clone.removeAttribute('role')
        clone.setAttribute('aria-hidden', 'true')
        clone.inert = true
        Object.assign(clone.style, {
          left: `${rect.left - bounds.left}px`,
          top: `${rect.top - bounds.top + container.scrollTop}px`,
          pointerEvents: 'none',
          zIndex: '1'
        })
        container.append(clone)
        animate(clone, [{ opacity: 1 }, { opacity: 0 }], () => { disposeExit(id) })
      }
    },
    cancel() {
      cancelled = true
      animations.forEach((animation) => { animation.cancel() })
      exits.forEach((_, id) => { disposeExit(id) })
    }
  }
}
