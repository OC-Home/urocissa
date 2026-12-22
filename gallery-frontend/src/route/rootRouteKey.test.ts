import { describe, expect, it } from 'vitest'
import { createRootRouteKey } from './rootRouteKey'

const common = {
  baseName: 'home',
  concurrencyNumber: 4
}

describe('root route key', () => {
  it('keeps the gallery mounted when switching collections', () => {
    const current = createRootRouteKey(common)

    expect(createRootRouteKey(common)).toBe(current)
    for (const baseName of ['all', 'favorite', 'archived', 'trashed', 'albums', 'videos']) {
      expect(createRootRouteKey({ ...common, baseName })).toBe(current)
    }
  })

  it('separates unrelated pages, public shares and worker topologies', () => {
    const current = createRootRouteKey(common)
    for (const baseName of ['share', 'login', 'config', 'links', 'tags', 'upload']) {
      expect(createRootRouteKey({ ...common, baseName })).not.toBe(current)
    }
    expect(createRootRouteKey({ ...common, concurrencyNumber: 8 })).not.toBe(current)
  })
})
