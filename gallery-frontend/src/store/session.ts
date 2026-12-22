import axios, { type InternalAxiosRequestConfig } from 'axios'
import { ref } from 'vue'
import { clearMediaCredentials } from '@/db/db'
import { THUMBNAIL_CACHE_NAME, LEGACY_THUMBNAIL_CACHE_NAME } from '@/worker/thumbnailBlobCache'

export interface Profile {
  id: string
  username: string
  displayName: string
  enabled: boolean
  lastLogin: number | null
}
interface Session {
  user: Profile
  expiresAt: number
  csrf: string
}

export const session = ref<Session | null>(null)
export const setupRequired = ref(false)
export const connectionError = ref(false)
export const logoutFailed = ref(false)
export const accountApi = axios.create({ timeout: 15000 })
let pending: Promise<void> | undefined
let timer: number | undefined
let ending = false
let channel: BroadcastChannel | undefined

export function protectWrite(config: InternalAxiosRequestConfig) {
  if (session.value && !['get', 'head'].includes(config.method ?? 'get') &&
      new URL(axios.getUri(config), window.location.href).origin === window.location.origin) {
    config.headers.set('X-CSRF-Token', session.value.csrf)
  }
  return config
}

export function expired(error: unknown) {
  return axios.isAxiosError(error) && error.response?.status === 401 &&
    error.response.headers['x-session-expired'] === '1'
}

export function accountError(error: unknown) {
  if (axios.isAxiosError(error)) {
    switch (error.response?.status) {
      case 400: return '请检查账号、显示名和密码格式'
      case 401: return '账号或密码错误，或账号不可用'
      case 403: return '请检查当前密码和访问地址是否正确'
      case 404: return '账号不存在，请刷新后重试'
      case 409: return '账号已存在，请更换登录名'
      case 429: return '操作频繁，请稍后重试'
    }
  }
  return '暂时无法连接服务，请重试'
}

async function clearPrivateCache() {
  const tasks: Promise<unknown>[] = [clearMediaCredentials()]
  if ('caches' in window) {
    tasks.push(caches.delete(THUMBNAIL_CACHE_NAME), caches.delete(LEGACY_THUMBNAIL_CACHE_NAME))
  }
  await Promise.allSettled(tasks)
}

export function endSession(notify = true) {
  if (ending) return
  ending = true
  session.value = null
  window.clearTimeout(timer)
  if (notify) channel?.postMessage('logout')
  // Replacing the document also terminates workers and releases Blob URLs.
  void Promise.race([clearPrivateCache(), new Promise(resolve => setTimeout(resolve, 1000))])
    .finally(() => { window.location.replace('/login') })
}

async function refresh() {
  try {
    const { data } = await accountApi.get<Session>('/get/session')
    if (ending) return
    if (session.value && session.value.csrf !== data.csrf) {
      window.location.replace('/home')
      return
    }
    session.value = data
    setupRequired.value = false
    connectionError.value = false
    window.clearTimeout(timer)
    timer = window.setTimeout(() => { endSession() }, Math.max(0, data.expiresAt * 1000 - Date.now()))
  } catch (error) {
    if (axios.isAxiosError(error) && error.response?.status === 401) {
      setupRequired.value = error.response.headers['x-setup-required'] === '1'
      connectionError.value = false
      if (session.value) endSession()
    } else {
      connectionError.value = true
    }
  }
}

export function checkSession() {
  pending ??= refresh().finally(() => { pending = undefined })
  return pending
}

export async function login(username: string, password: string) {
  await accountApi.post('/post/authenticate', { username, password })
  await checkSession()
  if (!session.value) throw new Error('Cookie unavailable')
  channel?.postMessage('login')
}

export async function logout() {
  try {
    await accountApi.post('/post/logout')
    endSession()
  } catch (error) {
    if (expired(error)) endSession()
    else logoutFailed.value = true
  }
}

export function startSessionChecks() {
  accountApi.interceptors.request.use(protectWrite)
  accountApi.interceptors.response.use(r => r, (error: unknown) => {
    if (expired(error) && session.value) endSession()
    throw error
  })
  if ('BroadcastChannel' in window) {
    channel = new BroadcastChannel('urocissa-session')
    channel.onmessage = ({ data }: MessageEvent<string>) => {
      if (data === 'logout' && session.value) endSession(false)
      if (data === 'login') window.location.replace('/home')
      if (data === 'verify' && session.value) void checkSession()
    }
  }
  window.addEventListener('focus', () => {
    if (session.value && !ending) void checkSession()
  })
  window.addEventListener('pagehide', () => {
    document.documentElement.hidden = true
  })
  window.addEventListener('pageshow', (event) => {
    if (event.persisted) window.location.reload()
  })
  window.setInterval(() => {
    if (session.value && !document.hidden && !ending) void checkSession()
  }, 60000)
  if ('caches' in window) {
    void Promise.allSettled([caches.delete(THUMBNAIL_CACHE_NAME), caches.delete(LEGACY_THUMBNAIL_CACHE_NAME)])
  }
  if (window.location.pathname === '/login') void clearPrivateCache()
}
