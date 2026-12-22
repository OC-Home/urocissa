import { serverErrorSchema } from '@/type/schemas'
import axios from 'axios'

export const STALE_GENERATION_REFRESH_MESSAGE =
  '选择的项目已失效，请刷新页面后重试。'

const serverMessages = new Map([
  ['Invalid item ID', '无效的媒体 ID。'],
  ['Item not found', '找不到该媒体。'],
  ['album not found', '找不到该相册。'],
  ['Select photos or videos to add to albums', '请选择要添加到相册的照片或视频。'],
  ['Saved search not found', '找不到这条已保存的搜索。'],
  ['Saved search order does not match the current list', '已保存的搜索列表已更改，请刷新后重新排序。'],
  ['A saved search with this name already exists', '此名称已被使用。'],
  ['An identical saved search already exists', '已保存相同的搜索。'],
  ['reindex job not found', '找不到该重建索引任务。'],
  ['An unexpected error occurred', '发生意外错误，请重试。']
])

export function errorDisplay(error: unknown, fallback?: string): string {
  if (axios.isAxiosError(error)) {
    console.error('Axios error:', error)

    const parsed = serverErrorSchema.safeParse(error.response?.data)
    if (parsed.success) {
      const message = parsed.data.message ?? parsed.data.error
      if (message !== undefined && message !== '') {
        if (message.toLowerCase().includes('stale generation') || message === 'selection is stale') {
          return STALE_GENERATION_REFRESH_MESSAGE
        }
        const missingItem = /^Item not found for id '([^']+)'$/.exec(message)
        if (missingItem) return `找不到 ID 为 ${missingItem[1]} 的媒体。`
        return serverMessages.get(message) ?? message
      }
    }

    if (fallback !== undefined) return fallback
    if (error.code === 'ECONNABORTED' || error.code === 'ETIMEDOUT') return '请求超时，请重试。'
    if (!error.response) return '无法连接服务器，请重试。'
    return `请求失败（HTTP ${error.response.status}）。`
  }

  return error instanceof Error ? error.message : fallback ?? '发生未知错误，请重试。'
}
