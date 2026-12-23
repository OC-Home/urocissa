import type { Router } from 'vue-router'

export async function navigateToAlbum(
  albumId: string,
  router: Router
): ReturnType<Router['push']> {
  const albumPath = `/albums/view/${albumId}/read`
  const route = router.currentRoute.value
  const query = route.meta.baseName === 'albums' ? { search: route.query.search } : {}
  return router.push({ path: albumPath, query })
}
