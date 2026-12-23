// src/router.ts

import {
  createRouter,
  createWebHistory,
  isNavigationFailure,
  RouteRecordRaw
} from 'vue-router'
import type { RouteLocationRaw } from 'vue-router'
import 'vue-router'

import { galleryFilters, type GalleryRoute } from './galleryFilters'
import { createRoute } from './createRoute'
import { tagsRoute } from './tagsRoute'
import { linksRoute } from './linksRoute'
import { checkSession, session } from '@/store/session'
import { loginRoute } from './loginRoute'
import { shareRoute } from './shareRoute'
import { configRoute } from './configRoute'
import { uploadRoute } from './uploadRoute'
import { locationMapRoute } from './locationMapRoute'
import {
  resetInitialMainLocateOverride,
  saveInitialMainLocateOverride
} from './initialRouteLocate'
import { withoutReaderOnlyQuery } from './routeQueryScope'

// ======================================
// Define Simple Static Routes
// ======================================

const simpleRoutes: RouteRecordRaw[] = [
  { path: '/', redirect: '/home' },
  tagsRoute,
  linksRoute,
  loginRoute,
  {
    path: '/account/:section(admins)?',
    name: 'account',
    component: () => import('@/components/Account/AccountPage.vue'),
    meta: {
      level: 1,
      getParentPage: () => ({ name: 'home', params: {}, query: {} }),
      baseName: 'account',
      getChildPage: () => ({ name: 'account', params: {}, query: {} })
    }
  },
  {
    path: '/android/:code(\\d+)?',
    name: 'androidDownload',
    component: () => import('@/components/Android/AndroidDownloads.vue'),
    meta: {
      level: 1,
      baseName: 'androidDownload',
      publicDownload: true,
      getParentPage: () => ({ name: 'login', params: {}, query: {} }),
      getChildPage: () => ({ name: 'androidDownload', params: {}, query: {} })
    }
  },
  {
    path: '/certificates',
    name: 'certificates',
    component: () => import('@/components/Page/CertificateDownloads.vue'),
    meta: {
      level: 1,
      baseName: 'certificates',
      publicDownload: true,
      getParentPage: () => ({ name: 'login', params: {}, query: {} }),
      getChildPage: () => ({ name: 'certificates', params: {}, query: {} })
    }
  },
  {
    path: '/account/android-releases',
    name: 'androidReleases',
    component: () => import('@/components/Android/AndroidReleaseAdmin.vue'),
    meta: {
      level: 1,
      baseName: 'androidReleases',
      getParentPage: () => ({ name: 'account', params: {}, query: {} }),
      getChildPage: () => ({ name: 'androidReleases', params: {}, query: {} })
    }
  },
  shareRoute,
  configRoute,
  {
    path: '/config',
    redirect: to => ({ name: 'config', query: { tab: to.query.tab === 'resources' || to.query.tab === 'cache' ? to.query.tab : 'server' } })
  },
  uploadRoute,
  locationMapRoute
]

const galleryRoutes = (Object.keys(galleryFilters) as GalleryRoute[]).flatMap(createRoute)
const routes: RouteRecordRaw[] = [...simpleRoutes, ...galleryRoutes]

// ======================================
// Create and Export the Router Instance
// ======================================

const router = createRouter({
  history: createWebHistory(),
  routes
})

router.beforeEach(async to => {
  if (to.meta.publicDownload === true) return true
  if (!session.value) await checkSession()
  if (!session.value && to.name !== 'login') return { name: 'login', replace: true }
  if (session.value && to.name === 'login') return { name: 'home', replace: true }
  return true
})

// Update the browser tab title based on the current route
router.afterEach((to) => {
  const baseName =
    typeof to.meta.baseName === 'string'
      ? to.meta.baseName
      : typeof to.name === 'string'
      ? to.name
      : undefined

  const baseTitleMap: Record<string, string> = {
    home: '照片',
    all: '全部项目',
    favorite: '收藏',
    archived: '归档',
    trashed: '回收站',
    albums: '相册',
    videos: '视频',
    locationMap: '地图',
    album: '相册',
    tags: '标签',
    links: '分享链接',
    login: '登录',
    account: '账号管理',
    androidDownload: 'Android 下载',
    androidReleases: 'Android 版本管理',
    certificates: 'HTTPS 证书',
    share: '分享',
    config: '设置',
    upload: '上传'
  }

  let baseTitle: string
  if (baseName != null && baseName !== '') {
    baseTitle = baseTitleMap[baseName] ?? baseName
  } else {
    baseTitle = typeof to.name === 'string' ? to.name : 'Urocissa'
  }
  const isView = typeof to.meta.isViewPage === 'boolean' ? to.meta.isViewPage : false
  const isRead = typeof to.meta.isReadPage === 'boolean' ? to.meta.isReadPage : false

  // When on a View page, append the hash (or subhash for read-view) to the title
  let suffix = ''
  if (isView) {
    const maybeHash =
      typeof to.params.subhash === 'string'
        ? to.params.subhash
        : typeof to.params.hash === 'string'
        ? to.params.hash
        : undefined
    if (maybeHash != null && maybeHash !== '') {
      suffix = `查看 ${maybeHash}`
    } else {
      suffix = '查看'
    }
  } else if (isRead) {
    suffix = '浏览'
  }

  const pageTitle = suffix ? `${baseTitle} ${suffix}` : baseTitle

  document.title = `${pageTitle} - Urocissa`
})

// Complete the initial parent history chain before mounting the app. No route
// component can start an API request while these synthetic navigations run.
export async function prepareInitialNestedHistory(): Promise<void> {
  await router.isReady()
  const to = router.currentRoute.value

  const meta = to.meta

  // Only act on initial load for nested pages (read/view)
  const isNested = meta.level > 1
  if (isNested) {
    const routeName = typeof to.name === 'string' ? to.name : undefined
    const baseName = typeof meta.baseName === 'string' ? meta.baseName : undefined
    if (routeName === undefined || baseName === undefined) return

    const q = to.query
    const parentQuery = withoutReaderOnlyQuery(q)
    const hashParam = typeof to.params.hash === 'string' ? to.params.hash : undefined
    if (baseName !== 'share' && hashParam !== undefined) {
      saveInitialMainLocateOverride(hashParam)
    }
    // subhash is not needed for ancestors, only for target which we restore via fullPath

    const chain: RouteLocationRaw[] = []
    // Always build from top-most parent to immediate parent to ensure multi-step back works
    if (routeName === `${baseName}ReadViewPage`) {
      if (hashParam === undefined) return
      chain.push({ name: baseName, query: parentQuery })
      chain.push({
        name: `${baseName}ViewPage`,
        params: { hash: hashParam },
        query: parentQuery
      })
      chain.push({ name: `${baseName}ReadPage`, params: { hash: hashParam }, query: q })
    } else if (routeName === `${baseName}ReadPage`) {
      if (hashParam === undefined) return
      chain.push({ name: baseName, query: parentQuery })
      chain.push({
        name: `${baseName}ViewPage`,
        params: { hash: hashParam },
        query: parentQuery
      })
    } else if (routeName === `${baseName}ViewPage`) {
      chain.push({ name: baseName, query: q })
    }

    if (chain.length > 0) {
      // Keep the target as a URL string. Passing a fullPath through the `path`
      // field can drop its query while Vue Router normalizes the location.
      const target: RouteLocationRaw = to.fullPath
      try {
        // Replace current entry with the first ancestor, then push remaining ancestors, then restore target
        const first = chain[0]
        if (first !== undefined) {
          const failure = await router.replace(first)
          if (isNavigationFailure(failure)) {
            resetInitialMainLocateOverride()
            return
          }
          for (let i = 1; i < chain.length; i++) {
            const step = chain[i]
            if (step !== undefined) {
              const failure = await router.push(step)
              if (isNavigationFailure(failure)) {
                resetInitialMainLocateOverride()
                return
              }
            }
          }
        }
        const failure = await router.push(target)
        if (isNavigationFailure(failure)) resetInitialMainLocateOverride()
      } catch {
        resetInitialMainLocateOverride()
      }
    }
  }
}

export default router
