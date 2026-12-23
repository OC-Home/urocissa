import type { RouteRecordRaw } from 'vue-router'

export const locationMapRoute: RouteRecordRaw = {
  path: '/map',
  name: 'locationMap',
  component: () => import('@/components/Page/LocationMapPage.vue'),
  meta: {
    basicString: null,
    level: 1,
    baseName: 'locationMap',
    getParentPage: () => ({ name: 'home', params: {}, query: {} }),
    getChildPage: (route) => ({ name: 'locationMap', params: {}, query: route.query })
  }
}
