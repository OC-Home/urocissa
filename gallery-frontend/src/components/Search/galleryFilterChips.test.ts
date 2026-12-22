import { describe, expect, it } from 'vitest'
import { describeGalleryFilters } from './galleryFilterChips'
import { buildAdvancedSearchFilter, createEmptyAdvancedSearchCriteria } from './advancedSearch'

describe('gallery filter chips', () => {
  it('removes a membership filter together with its implicit media constraint', () => {
    const query = buildAdvancedSearchFilter({
      ...createEmptyAdvancedSearchCriteria(),
      tag: '旅行',
      albumMembership: 'no-album'
    })

    expect(describeGalleryFilters(query)).toEqual({
      mediaOnly: true,
      chips: [
        { label: '旅行', remainingQuery: 'and(not(type:"album"), album:false)' },
        { label: '未加入相册', remainingQuery: 'tag:"旅行"' }
      ]
    })
  })

  it('preserves nested expressions and quoted commas when removing another filter', () => {
    const query = 'and(or(tag:"a,b", tag:"c"), type:"image", album:true)'
    const { chips, mediaOnly } = describeGalleryFilters(query)

    expect(mediaOnly).toBe(true)
    expect(chips.find(({ label }) => label === '已加入相册')?.remainingQuery).toBe(
      'and(or(tag:"a,b", tag:"c"), type:"image")'
    )
    expect(chips.find(({ label }) => label === '照片')?.remainingQuery).toBe(
      'and(or(tag:"a,b", tag:"c"), album:true)'
    )
  })

  it('shows plain-text searches as a single removable chip', () => {
    expect(describeGalleryFilters('海岸公路')).toEqual({
      mediaOnly: false,
      chips: [{ label: '海岸公路', remainingQuery: '' }]
    })
  })
})
