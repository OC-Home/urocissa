export const galleryFilters = {
  home: 'and(archived:false, trashed:false)',
  all: 'trashed:false',
  favorite: 'and(favorite:true, trashed:false)',
  archived: 'and(archived:true, trashed:false)',
  trashed: 'trashed:true',
  albums: 'and(type:"album", trashed:false)',
  videos: 'and(type:"video", archived:false, trashed:false)'
} as const

export type GalleryRoute = keyof typeof galleryFilters
