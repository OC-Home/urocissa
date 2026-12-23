import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import * as api from '@/api/uploadTasks'
import * as storage from '@/db/uploadFilesDb'
import { session } from './session'
import { useModalStore } from './modalStore'
import { useUploadStore } from './uploadStore'

vi.mock('@/api/uploadTasks', () => ({
  createUploadTask: vi.fn(),
  readUploadQueue: vi.fn(),
  readUploadTask: vi.fn(),
  saveUploadConcurrency: vi.fn(),
  sendUploadFile: vi.fn(),
  setUploadTaskPaused: vi.fn()
}))

vi.mock('@/db/uploadFilesDb', () => ({
  cacheUploadFiles: vi.fn(),
  cachedUploadIndexes: vi.fn(),
  readCachedUploadFile: vi.fn(),
  removeCachedUploadFiles: vi.fn()
}))

function media(name: string): File {
  return new File(['abcd'], name, { type: 'image/jpeg', lastModified: 1234 })
}

function login(id: string) {
  session.value = {
    user: { id, username: id, displayName: id, enabled: true, lastLogin: null },
    expiresAt: 86400, csrf: 'test'
  }
}

function task(total: number, id = 'task-id'): api.UploadTask {
  return { id, total, completed: 0, failed: 0, createdAt: 1, paused: false, albumIds: [], tags: [] }
}

function waitForAbort(signal: AbortSignal): Promise<void> {
  return new Promise((_resolve, reject) => {
    signal.addEventListener('abort', () => { reject(new Error('paused')) }, { once: true })
  })
}

describe('account upload tasks', () => {
  let store: ReturnType<typeof useUploadStore>

  beforeEach(() => {
    vi.resetAllMocks()
    setActivePinia(createPinia())
    login('admin-a')
    store = useUploadStore('mainId')
    vi.mocked(api.readUploadQueue).mockResolvedValue({ tasks: [], concurrency: 3 })
    vi.mocked(api.createUploadTask).mockImplementation(request => Promise.resolve({
      ...task(request.files.length, request.id), albumIds: request.albumIds, tags: request.tags
    }))
    vi.mocked(api.setUploadTaskPaused).mockImplementation((id, paused) => Promise.resolve({ ...task(5, id), paused }))
    vi.mocked(storage.cacheUploadFiles).mockResolvedValue(undefined)
    vi.mocked(storage.removeCachedUploadFiles).mockResolvedValue(undefined)
    vi.mocked(storage.cachedUploadIndexes).mockResolvedValue(new Set())
    vi.mocked(storage.readCachedUploadFile).mockResolvedValue(undefined)
  })

  afterEach(() => {
    session.value = null
    store.$dispose()
  })

  it('accepts 2,200 files in one selection and dispatches only the configured number in order', async () => {
    const sent = vi.mocked(api.sendUploadFile)
    sent.mockImplementation((_id, _index, _file, signal) => waitForAbort(signal))
    const files = Array.from({ length: 2200 }, (_, index) => media(`${index}.jpg`))
    await store.enqueueFiles(files, { albums: [{ id: 'album' }], tags: [' example '] }, { showSummaryPanel: false })

    expect(api.createUploadTask).toHaveBeenCalledOnce()
    const request = vi.mocked(api.createUploadTask).mock.calls[0]?.[0]
    expect(request?.files).toHaveLength(2200)
    expect(request?.files[2199]).toEqual({ name: '2199.jpg', size: 4, lastModified: 1234 })
    expect(request?.albumIds).toEqual(['album'])
    expect(request?.tags).toEqual(['example'])
    expect(store.orderedTasks[0]?.total).toBe(2200)
    expect(sent.mock.calls.map(([, index]) => index)).toEqual([0, 1, 2])
    expect(useModalStore('mainId').showUploadModal).toBe(false)

    vi.mocked(api.saveUploadConcurrency).mockResolvedValue(20)
    await store.changeConcurrency(20)
    expect(api.saveUploadConcurrency).toHaveBeenCalledWith(20)
    expect(sent).toHaveBeenCalledTimes(20)
    expect(store.transfers.size).toBe(20)
  })

  it('pauses all transfers in a task and starts no further files', async () => {
    const sent = vi.mocked(api.sendUploadFile)
    sent.mockImplementation((_id, _index, _file, signal) => waitForAbort(signal))
    await store.enqueueFiles(Array.from({ length: 5 }, (_, index) => media(`${index}.jpg`)))
    const id = store.orderedTasks[0]?.id ?? ''
    expect(useModalStore('mainId').showUploadModal).toBe(true)
    await store.pauseTask(id)

    expect(api.setUploadTaskPaused).toHaveBeenCalledWith(id, true)
    expect(sent.mock.calls.every(([, , , signal]) => signal.aborted)).toBe(true)
    expect(sent).toHaveBeenCalledTimes(3)
    expect(store.running.has(id)).toBe(false)
    expect(store.orderedTasks[0]?.paused).toBe(true)
  })

  it('restores a paused task, skips completed files and retries after reselecting originals', async () => {
    const saved = { ...task(3), completed: 1, paused: true }
    const first = media('done.jpg')
    const second = media('cached.jpg')
    const third = media('missing.jpg')
    const describe = ({ name, size, lastModified }: File) => ({ name, size, lastModified })
    vi.mocked(api.readUploadQueue).mockResolvedValue({ tasks: [saved], concurrency: 5 })
    vi.mocked(api.readUploadTask).mockResolvedValue({ task: saved, files: [
      { ...describe(first), completed: true }, describe(second), describe(third)
    ] })
    vi.mocked(api.setUploadTaskPaused).mockResolvedValue({ ...saved, paused: false })
    vi.mocked(storage.cachedUploadIndexes).mockResolvedValue(new Set([0, 1]))
    vi.mocked(storage.readCachedUploadFile).mockResolvedValue(second)
    vi.mocked(api.sendUploadFile).mockResolvedValue(undefined)

    await store.loadQueue()
    expect(store.concurrency).toBe(5)
    await store.resumeTask(saved.id)
    await vi.waitFor(() => { expect(store.running.has(saved.id)).toBe(false) })
    expect(vi.mocked(api.sendUploadFile).mock.calls.map(([, index]) => index)).toEqual([1])
    expect(store.missing.get(saved.id)).toBe(1)

    vi.mocked(api.readUploadTask).mockResolvedValue({
      task: { ...saved, completed: 2, paused: false },
      files: [{ ...describe(first), completed: true }, { ...describe(second), completed: true }, describe(third)]
    })
    await store.resumeTask(saved.id, [first, second, third])
    await vi.waitFor(() => { expect(store.orderedTasks[0]?.completed).toBe(3) })
    expect(vi.mocked(api.sendUploadFile).mock.calls.map(([, index]) => index)).toEqual([1, 2])
    expect(store.missing.has(saved.id)).toBe(false)
  })

  it('clears the previous account queue and aborts its requests when the session changes', async () => {
    const sent = vi.mocked(api.sendUploadFile)
    sent.mockImplementation((_id, _index, _file, signal) => waitForAbort(signal))
    await store.enqueueFiles([media('admin-a.jpg')])
    expect(store.transfers.size).toBe(1)
    login('admin-b')
    expect(sent.mock.calls[0]?.[3].aborted).toBe(true)
    expect(store.orderedTasks).toHaveLength(0)
    expect(store.details.size).toBe(0)
    await store.loadQueue()
    expect(store.orderedTasks).toHaveLength(0)
  })
})
