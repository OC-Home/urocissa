import { AxiosHeaders } from 'axios'
import { afterEach, expect, it, vi } from 'vitest'
import { expired, protectWrite, session } from './session'

vi.mock('@/db/db', () => ({ clearMediaCredentials: vi.fn() }))

afterEach(() => {
  session.value = null
  vi.unstubAllGlobals()
})

it('only attaches CSRF credentials to same-origin writes with a session', () => {
  const origin = 'https://gallery.example'
  vi.stubGlobal('window', { location: { href: origin + '/home', origin } })
  const token = (method: string, url: string, baseURL?: string) =>
    protectWrite({ method, url, baseURL, headers: new AxiosHeaders() }).headers.get('X-CSRF-Token')
  expect(token('post', '/post/authenticate')).toBeUndefined()
  session.value = {
    user: { id: '1', username: 'admin', displayName: 'Admin', enabled: true, lastLogin: null },
    expiresAt: 123, csrf: 'current'
  }
  expect(token('post', '/post/logout')).toBe('current')
  expect(token('put', origin + '/put/account/profile')).toBe('current')
  expect(token('get', '/get/admins')).toBeUndefined()
  expect(token('post', '//external.example/upload')).toBeUndefined()
  expect(token('post', '/upload', 'https://external.example')).toBeUndefined()
})

it('distinguishes expired sessions from rejected share credentials', () => {
  const error = (headers: Record<string, string>) => ({
    isAxiosError: true, response: { status: 401, headers }
  })
  expect(expired(error({}))).toBe(false)
  expect(expired(error({ 'x-session-expired': '1' }))).toBe(true)
  expect(expired(new Error('Network error'))).toBe(false)
})
