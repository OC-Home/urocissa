export function getThumbnailSrc(hash: string, cacheVersion: number): string {
  const fileName = cacheVersion === 0 ? `${hash}.jpg` : `${hash}-v${cacheVersion}.jpg`
  return `/object/private/compressed/${hash.slice(0, 2)}/${fileName}`
}

export function getAdminThumbnailSrc(id: string, cacheVersion: number): string {
  return `/get/thumbnail/${encodeURIComponent(id)}/${cacheVersion}`
}
