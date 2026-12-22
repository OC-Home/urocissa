import type { GallerySortOrder } from '@/type/types'

export interface GallerySearchSubmission {
  query: string
  sortOrder: GallerySortOrder
}

export interface QuickSortPresentation {
  icon: string
  ariaLabel: string
}

export function parseGallerySortOrder(value: unknown): GallerySortOrder {
  return value === 'ascending' || value === 'random' ? value : 'descending'
}

export function nextQuickSortOrder(sortOrder: GallerySortOrder): GallerySortOrder {
  return sortOrder === 'descending' ? 'ascending' : 'descending'
}

export function getQuickSortPresentation(
  sortOrder: GallerySortOrder
): QuickSortPresentation {
  switch (sortOrder) {
    case 'ascending':
      return {
        icon: 'mdi-sort-ascending',
        ariaLabel: '当前为升序排列，点击切换为降序。'
      }
    case 'random':
      return {
        icon: 'mdi-shuffle',
        ariaLabel: '当前为随机排列，点击切换为降序。'
      }
    case 'descending':
      return {
        icon: 'mdi-sort-descending',
        ariaLabel: '当前为降序排列，点击切换为升序。'
    }
  }
}
