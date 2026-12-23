import axios from 'axios'
import { filesize } from 'filesize'
import { accountApi } from '@/store/session'

export interface AndroidRelease {
  versionCode: number
  versionName: string
  notes: string
  size: number
  createdAt: number
  publishedAt: number | null
}

const publicPath = '/api/android/releases'
const adminPath = '/api/admin/android/releases'

export const androidApkLimit = 512 * 1024 * 1024
export const androidApkUrl = (version: number | 'latest') => `${publicPath}/${version}/apk`

export async function readAndroidReleases(manage = false): Promise<AndroidRelease[]> {
  return (await accountApi.get<AndroidRelease[]>(manage ? adminPath : publicPath)).data
}

export async function uploadAndroidRelease(
  file: File,
  code: number,
  name: string,
  signal: AbortSignal,
  onProgress: (loaded: number) => void
): Promise<AndroidRelease> {
  const response = await accountApi.post<AndroidRelease>(adminPath, file, {
    params: { code, name },
    headers: { 'Content-Type': 'application/vnd.android.package-archive' },
    timeout: 0,
    signal,
    onUploadProgress: ({ loaded }) => { onProgress(loaded) }
  })
  return response.data
}

export async function updateAndroidRelease(
  code: number,
  notes: string,
  published: boolean
): Promise<AndroidRelease> {
  return (await accountApi.put<AndroidRelease>(`${adminPath}/${code}`, { notes, published })).data
}

export async function deleteAndroidRelease(code: number): Promise<void> {
  await accountApi.delete(`${adminPath}/${code}`)
}

const releaseDate = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium' })

export function androidReleaseSummary(release: AndroidRelease): string {
  return `${filesize(release.size)} · ${releaseDate.format(release.publishedAt ?? release.createdAt)}`
}

export function androidReleaseError(error: unknown): string {
  if (axios.isAxiosError(error)) {
    switch (error.response?.status) {
      case 400: return '请检查 APK 文件、版本信息和版本说明。'
      case 401:
      case 403: return '请重新登录管理员账号后重试。'
      case 404: return '这个版本已不存在，请刷新列表。'
      case 409: return '版本号已存在，或服务器正在接收另一个 APK。'
      case 413: return 'APK 文件不能超过 512 MiB。'
    }
  }
  return '暂时无法完成操作，请重试。'
}
