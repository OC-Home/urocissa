import axios from 'axios'
import { defineStore } from 'pinia'
import { computed, ref, shallowReactive, watch } from 'vue'
import {
  createUploadTask, readUploadQueue, readUploadTask, saveUploadConcurrency,
  sendUploadFile, setUploadTaskPaused, type UploadFileDescription, type UploadTask
} from '@/api/uploadTasks'
import {
  cacheUploadFiles, cachedUploadIndexes, readCachedUploadFile, removeCachedUploadFiles
} from '@/db/uploadFilesDb'
import { errorDisplay } from '@/script/utils/errorDisplay'
import { useMessageStore } from './messageStore'
import { useModalStore } from './modalStore'
import { session } from './session'
import type { IsolationId } from '@type/types'

export const IMAGE_EXTENSIONS = ['jpg', 'jpeg', 'jfif', 'jpe', 'png', 'tif', 'tiff', 'webp', 'bmp']
export const VIDEO_EXTENSIONS = ['gif', 'mp4', 'webm', 'mkv', 'mov', 'avi', 'flv', 'wmv', 'mpeg']
export const SUPPORTED_MEDIA_EXTENSIONS = [...IMAGE_EXTENSIONS, ...VIDEO_EXTENSIONS]
const uploadAccept = SUPPORTED_MEDIA_EXTENSIONS.map(extension => `.${extension}`).join(',')

interface UploadShareContext {
  albumId: string
  shareId: string
  password?: string | null
}

export interface UploadPresetAlbum {
  id: string
  name?: string | null
}

export interface UploadTarget {
  albums?: UploadPresetAlbum[]
  tags?: string[]
  share?: UploadShareContext
}

interface UploadPresentationOptions {
  showSummaryPanel?: boolean
}

export interface UploadTransfer {
  index: number
  taskId: string
  controller: AbortController
  percent: number
  processing: boolean
}

interface UploadRun {
  indexes: number[]
  next: number
}

const defaultConcurrency = 3

function fileDescription(file: File): UploadFileDescription {
  return { name: file.name, size: file.size, lastModified: file.lastModified }
}

function selectFiles(accept: (files: FileList) => void): void {
  const input = document.createElement('input')
  input.type = 'file'
  input.multiple = true
  input.accept = uploadAccept
  input.hidden = true
  input.addEventListener('change', () => {
    const files = input.files
    input.remove()
    if (files !== null && files.length > 0) accept(files)
  }, { once: true })
  input.addEventListener('cancel', () => { input.remove() }, { once: true })
  document.body.appendChild(input)
  input.click()
}

function fileKey(file: UploadFileDescription): string {
  return JSON.stringify([file.name, file.size, file.lastModified])
}

function matchFiles(files: ArrayLike<File>, descriptions: UploadFileDescription[]): Map<number, File> {
  const selected = new Map<string, File[]>()
  for (const file of Array.from(files)) {
    const key = fileKey(file)
    const group = selected.get(key) ?? []
    group.push(file)
    selected.set(key, group)
  }
  const positions = new Map<string, number[]>()
  descriptions.forEach((file, index) => {
    const key = fileKey(file)
    if (!selected.has(key)) return
    const group = positions.get(key) ?? []
    group.push(index)
    positions.set(key, group)
  })

  const matched = new Map<number, File>()
  for (const [key, indexes] of positions) {
    const group = selected.get(key) ?? []
    if (group.length !== indexes.length) continue
    indexes.forEach((index, occurrence) => {
      const file = group[occurrence]
      if (file !== undefined && descriptions[index]?.completed !== true) matched.set(index, file)
    })
  }
  return matched
}

function pauseForBrowser(): Promise<void> {
  return new Promise(resolve => setTimeout(resolve, 0))
}

function uploadConflict(error: unknown): string | undefined {
  if (!axios.isAxiosError<unknown>(error) || error.response?.status !== 409) return undefined
  const body = error.response.data
  if (typeof body === 'object' && body !== null && 'message' in body && typeof body.message === 'string') {
    return body.message
  }
}

export const useUploadStore = (isolationId: IsolationId) =>
  defineStore('uploadStore' + isolationId, () => {
    const accountId = computed(() => session.value?.user.id)
    const tasks = shallowReactive(new Map<string, UploadTask>())
    const details = shallowReactive(new Map<string, UploadFileDescription[]>())
    const transfers = shallowReactive(new Map<AbortController, UploadTransfer>())
    const running = shallowReactive(new Set<string>())
    const changing = shallowReactive(new Set<string>())
    const missing = shallowReactive(new Map<string, number>())
    const notices = shallowReactive(new Map<string, string>())
    const localFiles = new Map<string, Map<number, File>>()
    const runs = new Map<string, UploadRun>()
    const concurrency = ref(defaultConcurrency)
    const loading = ref(false)
    const creating = ref(0)
    const savingConcurrency = ref(false)
    const queueError = ref('')
    const presignAlbumIds = ref<string[]>([])
    const presignTags = ref<string[]>([])
    const lastTaskId = ref<string>()
    let loadedOwner: string | undefined
    let queueRequest: Promise<void> | undefined

    const orderedTasks = computed(() =>
      [...tasks.values()].sort((left, right) => right.createdAt - left.createdAt)
    )
    const summaryTask = computed(() => tasks.get(running.values().next().value ?? lastTaskId.value ?? ''))
    const hasActiveWork = computed(() => running.size > 0 || creating.value > 0)

    watch(accountId, () => {
      for (const controller of transfers.keys()) controller.abort()
      tasks.clear()
      details.clear()
      transfers.clear()
      runs.clear()
      running.clear()
      changing.clear()
      missing.clear()
      notices.clear()
      localFiles.clear()
      concurrency.value = defaultConcurrency
      queueError.value = ''
      loading.value = false
      creating.value = 0
      savingConcurrency.value = false
      lastTaskId.value = undefined
      loadedOwner = undefined
      queueRequest = undefined
      presignAlbumIds.value = []
      presignTags.value = []
    }, { flush: 'sync' })

    function progress(task: UploadTask): number {
      if (task.total === 0 || task.completed === task.total) return 100
      let uploaded = task.completed
      for (const transfer of transfers.values()) {
        if (transfer.taskId === task.id && !transfer.controller.signal.aborted) uploaded += transfer.percent / 100
      }
      return Math.min(99, Math.floor(uploaded * 100 / task.total))
    }

    function loadQueue(): Promise<void> {
      const owner = accountId.value
      if (owner === undefined) return Promise.resolve()
      queueRequest ??= refreshQueue(owner)
      return queueRequest
    }

    async function refreshQueue(owner: string): Promise<void> {
      loading.value = true
      queueError.value = ''
      try {
        const queue = await readUploadQueue()
        if (accountId.value !== owner) return
        loadedOwner = owner
        if (!savingConcurrency.value) concurrency.value = queue.concurrency
        for (const task of queue.tasks) {
          if (!running.has(task.id) && !changing.has(task.id)) tasks.set(task.id, task)
        }
      } catch (error) {
        if (accountId.value === owner) queueError.value = errorDisplay(error, '无法读取上传任务')
      } finally {
        if (accountId.value === owner) {
          loading.value = false
          queueRequest = undefined
        }
      }
    }

    function setDetails(id: string, files: UploadFileDescription[]) {
      const rows = files.map(file => shallowReactive(file))
      details.set(id, rows)
      return rows
    }

    async function loadDetails(id: string): Promise<void> {
      const owner = accountId.value
      if (owner === undefined || changing.has(id) || running.has(id)) return
      changing.add(id)
      notices.delete(id)
      try {
        const result = await readUploadTask(id)
        if (accountId.value !== owner) return
        tasks.set(id, result.task)
        setDetails(id, result.files)
      } catch (error) {
        if (accountId.value === owner) notices.set(id, errorDisplay(error, '无法读取文件列表'))
      } finally {
        if (accountId.value === owner) changing.delete(id)
      }
    }

    async function changeConcurrency(value: number): Promise<void> {
      const owner = accountId.value
      if (owner === undefined || savingConcurrency.value || value === concurrency.value) return
      savingConcurrency.value = true
      queueError.value = ''
      try {
        const limit = await saveUploadConcurrency(value)
        if (accountId.value !== owner) return
        concurrency.value = limit
        pump(owner)
      } catch (error) {
        if (accountId.value === owner) queueError.value = errorDisplay(error, '无法保存上传并发数')
      } finally {
        if (accountId.value === owner) savingConcurrency.value = false
      }
    }

    async function cacheSources(owner: string, id: string, sources: Map<number, File>): Promise<void> {
      const indexes = [...sources.keys()]
      try {
        for (let offset = 0; offset < indexes.length && accountId.value === owner; offset += 8) {
          const batch: [number, File][] = []
          for (const index of indexes.slice(offset, offset + 8)) {
            const file = sources.get(index)
            if (file !== undefined) batch.push([index, file])
          }
          if (batch.length > 0) await cacheUploadFiles(owner, id, batch)
        }
      } catch {
        if (accountId.value === owner && sources.size > 0) {
          notices.set(id, '部分文件未能保存到本机。关闭网页后，继续任务时可能需要重新选择文件。')
        }
      }
    }

    function startRun(owner: string, id: string, indexes: number[]): void {
      if (indexes.length === 0) return
      runs.set(id, { indexes, next: 0 })
      running.add(id)
      lastTaskId.value = id
      pump(owner)
    }

    async function enqueueFiles(
      files: ArrayLike<File>,
      target?: UploadTarget,
      presentation?: UploadPresentationOptions
    ): Promise<void> {
      const owner = accountId.value
      if (owner === undefined || files.length === 0) return
      creating.value++
      queueError.value = ''
      try {
        const id = crypto.randomUUID()
        const descriptions: UploadFileDescription[] = []
        const sources = new Map<number, File>()
        const albumIds = target?.share === undefined
          ? [...new Set(target?.albums?.map(album => album.id).filter(Boolean))]
          : [target.share.albumId]
        const tags = [...new Set(target?.tags?.map(tag => tag.trim()).filter(Boolean))]
        for (let index = 0; index < files.length; index++) {
          if (index % 128 === 0) {
            await pauseForBrowser()
            if (accountId.value !== owner) return
          }
          const file = files[index]
          if (file === undefined) continue
          sources.set(descriptions.length, file)
          descriptions.push(fileDescription(file))
        }
        if (loadedOwner !== owner) await loadQueue()
        if (accountId.value !== owner) return
        const task = await createUploadTask({ id, files: descriptions, albumIds, tags })
        if (accountId.value !== owner) return
        tasks.set(id, task)
        setDetails(id, descriptions)
        localFiles.set(id, sources)
        void cacheSources(owner, id, sources)
        if (presentation?.showSummaryPanel !== false) useModalStore('mainId').showUploadModal = true
        startRun(owner, id, [...sources.keys()])
      } catch (error) {
        if (accountId.value === owner) {
          queueError.value = errorDisplay(error, '无法创建上传任务，请重试')
          if (presentation?.showSummaryPanel !== false) useMessageStore(isolationId).error(queueError.value)
        }
      } finally {
        if (accountId.value === owner) creating.value--
      }
    }

    function openFilePicker(target?: UploadTarget, presentation?: UploadPresentationOptions): void {
      selectFiles(files => { void enqueueFiles(files, target, presentation) })
    }

    function stopRun(id: string): void {
      running.delete(id)
      runs.delete(id)
      for (const transfer of transfers.values()) {
        if (transfer.taskId === id) transfer.controller.abort()
      }
    }

    async function pauseTask(id: string): Promise<void> {
      const owner = accountId.value
      if (owner === undefined || changing.has(id)) return
      changing.add(id)
      stopRun(id)
      try {
        const task = await setUploadTaskPaused(id, true)
        if (accountId.value === owner) tasks.set(id, task)
      } catch (error) {
        if (accountId.value === owner) notices.set(id, errorDisplay(error, '无法保存暂停状态'))
      } finally {
        if (accountId.value === owner) changing.delete(id)
      }
    }

    async function resumeTask(id: string, replacements?: ArrayLike<File>): Promise<void> {
      const owner = accountId.value
      if (owner === undefined || changing.has(id) || running.has(id)) return
      changing.add(id)
      notices.delete(id)
      missing.delete(id)
      try {
        const result = await readUploadTask(id)
        if (accountId.value !== owner) return
        tasks.set(id, result.task)
        setDetails(id, result.files)
        const cached = await cachedUploadIndexes(owner, id).catch(() => new Set<number>())
        if (accountId.value !== owner) return
        const sources = localFiles.get(id) ?? new Map<number, File>()
        localFiles.set(id, sources)
        if (replacements !== undefined) {
          const matches = matchFiles(replacements, result.files)
          for (const [index, file] of matches) sources.set(index, file)
        }
        const available: number[] = []
        const completed: number[] = []
        let unavailable = 0
        result.files.forEach((file, index) => {
          if (file.completed === true) {
            completed.push(index)
            sources.delete(index)
          } else if (sources.has(index) || cached.has(index)) {
            available.push(index)
          } else {
            unavailable++
          }
        })
        if (completed.length > 0) void removeCachedUploadFiles(owner, id, completed).catch(() => undefined)
        if (replacements !== undefined) void cacheSources(owner, id, sources)
        if (unavailable > 0) missing.set(id, unavailable)
        if (available.length === 0) return
        if (result.task.paused) {
          const task = await setUploadTaskPaused(id, false)
          if (accountId.value !== owner) return
          tasks.set(id, task)
        }
        startRun(owner, id, available)
      } catch (error) {
        if (accountId.value === owner) notices.set(id, errorDisplay(error, '无法继续上传任务'))
      } finally {
        if (accountId.value === owner) changing.delete(id)
      }
    }

    function reselectFiles(id: string): void {
      selectFiles(files => { void resumeTask(id, files) })
    }

    function pump(owner: string): void {
      if (accountId.value !== owner) return
      for (const [id, run] of runs) {
        while (transfers.size < concurrency.value && run.next < run.indexes.length) {
          const index = run.indexes[run.next++]
          if (index !== undefined) void upload(owner, id, index)
        }
        if (run.next >= run.indexes.length && ![...transfers.values()].some(transfer => transfer.taskId === id)) {
          runs.delete(id)
          running.delete(id)
        }
        if (transfers.size >= concurrency.value) break
      }
    }

    async function upload(owner: string, id: string, index: number): Promise<void> {
      const controller = new AbortController()
      const stopped = (): boolean => controller.signal.aborted || accountId.value !== owner
      const transfer = shallowReactive<UploadTransfer>({ index, taskId: id, controller, percent: 0, processing: false })
      transfers.set(controller, transfer)
      try {
        const source = localFiles.get(id)?.get(index) ?? await readCachedUploadFile(owner, id, index).catch(() => undefined)
        if (stopped()) return
        if (source === undefined) {
          missing.set(id, (missing.get(id) ?? 0) + 1)
          return
        }
        for (let attempt = 0; ; attempt++) {
          try {
            await sendUploadFile(id, index, source, controller.signal, event => {
              if (controller.signal.aborted) return
              const total = event.total ?? source.size
              transfer.percent = total === 0 ? 0 : Math.min(100, Math.floor(100 * event.loaded / total))
              transfer.processing = transfer.percent === 100
            })
            break
          } catch (error) {
            if (uploadConflict(error) !== 'Upload slot busy' || attempt >= 15) throw error
            await new Promise(resolve => setTimeout(resolve, Math.min(2000, 400 * (attempt + 1))))
            if (stopped()) return
          }
        }
        if (stopped()) return
        updateFileResult(id, index)
        localFiles.get(id)?.delete(index)
        void removeCachedUploadFiles(owner, id, [index]).catch(() => undefined)
      } catch (error) {
        if (stopped()) return
        if (uploadConflict(error) === 'Upload task paused') {
          stopRun(id)
          const task = tasks.get(id)
          if (task !== undefined) tasks.set(id, { ...task, paused: true })
        } else {
          updateFileResult(id, index, errorDisplay(error, '上传失败，可以继续任务重试'))
        }
      } finally {
        transfers.delete(controller)
        pump(owner)
      }
    }

    function updateFileResult(id: string, index: number, error?: string): void {
      const task = tasks.get(id)
      const file = details.get(id)?.[index]
      if (task === undefined || file === undefined || file.completed === true) return
      tasks.set(id, {
        ...task,
        completed: task.completed + Number(error === undefined),
        failed: task.failed - Number(file.error !== undefined) + Number(error !== undefined)
      })
      file.completed = error === undefined
      file.error = error
    }

    return {
      accountId, orderedTasks, details, transfers, running, changing, missing, notices,
      concurrency, loading, creating, savingConcurrency, queueError, presignAlbumIds, presignTags,
      summaryTask, hasActiveWork, progress, loadQueue, loadDetails, changeConcurrency, enqueueFiles,
      openFilePicker, pauseTask, resumeTask, reselectFiles
    }
  })()
