import type { AxiosProgressEvent } from 'axios'
import { accountApi } from '@/store/session'

export interface UploadFileDescription {
  name: string
  size: number
  lastModified: number
  completed?: boolean
  error?: string
}

export interface UploadTask {
  id: string
  createdAt: number
  total: number
  completed: number
  failed: number
  paused: boolean
  albumIds: string[]
  tags: string[]
}

export interface UploadTaskDetail {
  task: UploadTask
  files: UploadFileDescription[]
}

interface UploadQueue {
  concurrency: number
  tasks: UploadTask[]
}

export interface NewUploadTask {
  id: string
  files: UploadFileDescription[]
  albumIds: string[]
  tags: string[]
}

const tasksPath = '/upload/tasks'

export async function readUploadQueue() {
  return (await accountApi.get<UploadQueue>(tasksPath)).data
}

export async function readUploadTask(id: string) {
  return (await accountApi.get<UploadTaskDetail>(`${tasksPath}/${id}`)).data
}

export async function createUploadTask(task: NewUploadTask) {
  return (await accountApi.post<UploadTask>(tasksPath, task, { timeout: 60_000 })).data
}

export async function saveUploadConcurrency(concurrency: number) {
  return (await accountApi.put<{ concurrency: number }>('/upload/settings', { concurrency })).data.concurrency
}

export async function setUploadTaskPaused(id: string, paused: boolean) {
  return (await accountApi.put<UploadTask>(`${tasksPath}/${id}/paused`, { paused })).data
}

export async function sendUploadFile(
  taskId: string,
  index: number,
  file: File,
  signal: AbortSignal,
  onUploadProgress: (event: AxiosProgressEvent) => void
) {
  const form = new FormData()
  form.append('file', file)
  form.append('lastModified', String(file.lastModified))
  await accountApi.post(`${tasksPath}/${taskId}/files/${index}`, form, {
    signal,
    timeout: 0,
    onUploadProgress
  })
}
