import axios from 'axios'

export interface FsCompletion {
  roots: string[]
  children: string[]
  is_default: boolean
}

export const fetchFsCompletion = async (path: string): Promise<FsCompletion> => {
  const response = await axios.get<FsCompletion>('/get/path-completion', {
    params: { path }
  })
  return response.data
}

export type FolderImportState = 'idle' | 'running' | 'completed' | 'canceled' | 'failed'

export interface FolderImportStatus {
  jobId: number
  state: FolderImportState
  root: string | null
  scanned: number
  matched: number
  scanComplete: boolean
  queued: number
  processing: number
  processed: number
  duplicates: number
  skipped?: number
  canceled: number
  scanErrors: number
  lastScanError: string | null
  currentFile: string | null
  concurrency: number
  retryable: number
  errors: { path: string; reason: string }[]
  failed: number
  startedAt: number | null
  finishedAt: number | null
  cancelRequested: boolean
}

export const startFolderImport = async (path: string): Promise<void> => {
  await axios.post('/post/import/folder', { path })
}

export const importErrorPageSize = 5

export const getFolderImportStatus = async (page: number): Promise<FolderImportStatus> => {
  const response = await axios.get<FolderImportStatus>('/get/import/folder/status', {
    params: { offset: (page - 1) * importErrorPageSize }
  })
  return response.data
}

export const cancelFolderImport = async (jobId: number): Promise<void> => {
  await axios.post('/post/import/folder/cancel', null, { params: { job_id: jobId } })
}

export const retryFolderImport = async (jobId: number): Promise<void> => {
  await axios.post('/post/import/folder/retry', null, { params: { job_id: jobId } })
}
