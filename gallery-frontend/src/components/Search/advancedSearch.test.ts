import { describe, expect, it } from 'vitest'
import { generateJsonString } from '@/script/lexer/generateJson'
import {
  buildAdvancedSearchFilter,
  createEmptyAdvancedSearchCriteria,
  type AdvancedSearchCriteria
} from './advancedSearch'

function criteria(overrides: Partial<AdvancedSearchCriteria> = {}): AdvancedSearchCriteria {
  return { ...createEmptyAdvancedSearchCriteria(), ...overrides }
}

describe('advanced search filter builder', () => {
  it('returns an empty filter when every criterion is empty or all', () => {
    expect(buildAdvancedSearchFilter(criteria())).toBe('')
    expect(createEmptyAdvancedSearchCriteria().sortOrder).toBe('descending')
    expect(createEmptyAdvancedSearchCriteria('random').sortOrder).toBe('random')
  })

  it('returns a single atomic expression without an and wrapper', () => {
    expect(buildAdvancedSearchFilter(criteria({ filename: '  vacation/photo.jpg  ' }))).toBe(
      'path:"vacation/photo.jpg"'
    )
  })

  it('trims and escapes quotes and backslashes', () => {
    expect(buildAdvancedSearchFilter(criteria({ keyword: '  C:\\photos "summer"  ' }))).toBe(
      'any:"C:\\\\photos \\"summer\\""'
    )
  })

  it('combines populated fields and includes the album media type', () => {
    expect(
      buildAdvancedSearchFilter(
        criteria({
          keyword: 'sunset',
          tag: 'family',
          extension: 'jpg',
          cameraMake: 'Canon',
          cameraModel: 'R5',
          mediaType: 'album',
          sortOrder: 'ascending'
        })
      )
    ).toBe(
      'and(any:"sunset", tag:"family", ext:"jpg", make:"Canon", model:"R5", type:"album")'
    )
  })

  it('handles nullable camera fields and trims selected or manually entered values', () => {
    expect(
      buildAdvancedSearchFilter(
        criteria({ cameraMake: '  Canon  ', cameraModel: null, mediaType: 'image' })
      )
    ).toBe('and(make:"Canon", type:"image")')
  })

  it.each([
    ['in-album', true],
    ['no-album', false]
  ] as const)('sends the %s filter without matching album records', (albumMembership, exists) => {
    const filter = buildAdvancedSearchFilter(criteria({ albumMembership }))

    expect(JSON.parse(generateJsonString(filter))).toEqual({
      And: [{ Not: { ExtType: 'album' } }, { Album: exists }]
    })
  })

  it('combines album membership with other media filters', () => {
    expect(
      buildAdvancedSearchFilter(
        criteria({ tag: 'family', mediaType: 'video', albumMembership: 'in-album' })
      )
    ).toBe('and(tag:"family", type:"video", album:true)')
  })
})
