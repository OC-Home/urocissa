const storeName = 'files'
let connection: Promise<IDBDatabase> | undefined

function openUploads(): Promise<IDBDatabase> {
  connection ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('urocissa-uploads', 1)
    request.onupgradeneeded = () => request.result.createObjectStore(storeName)
    request.onerror = () => { reject(request.error ?? new Error('无法打开本机上传缓存')) }
    request.onblocked = () => { reject(new Error('无法打开本机上传缓存')) }
    request.onsuccess = () => {
      const database = request.result
      database.onversionchange = () => {
        database.close()
        connection = undefined
      }
      resolve(database)
    }
  }).catch((error: unknown) => {
    connection = undefined
    throw error
  })
  return connection
}

function transactionDone(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => { resolve() }
    transaction.onabort = () => { reject(transaction.error ?? new Error('本机上传缓存写入已中断')) }
    transaction.onerror = () => { reject(transaction.error ?? new Error('无法写入本机上传缓存')) }
  })
}

export async function cacheUploadFiles(
  owner: string, task: string, files: Iterable<readonly [number, File]>
): Promise<void> {
  const database = await openUploads()
  const transaction = database.transaction(storeName, 'readwrite')
  const done = transactionDone(transaction)
  const store = transaction.objectStore(storeName)
  try {
    for (const [index, file] of files) store.put(file, [owner, task, index])
  } catch (error) {
    transaction.abort()
    await done.catch(() => undefined)
    throw error
  }
  await done
}

export async function cachedUploadIndexes(owner: string, task: string): Promise<Set<number>> {
  const database = await openUploads()
  const range = IDBKeyRange.bound([owner, task, 0], [owner, task, Number.MAX_SAFE_INTEGER])
  const request = database.transaction(storeName).objectStore(storeName).getAllKeys(range)
  return new Promise((resolve, reject) => {
    request.onerror = () => { reject(request.error ?? new Error('无法读取本机上传缓存')) }
    request.onsuccess = () => {
      const indexes = new Set<number>()
      for (const key of request.result) {
        const index: unknown = Array.isArray(key) ? key[2] : undefined
        if (typeof index === 'number') indexes.add(index)
      }
      resolve(indexes)
    }
  })
}

export async function readCachedUploadFile(owner: string, task: string, index: number): Promise<File | undefined> {
  const database = await openUploads()
  const request = database.transaction(storeName).objectStore(storeName).get([owner, task, index])
  return new Promise((resolve, reject) => {
    request.onerror = () => { reject(request.error ?? new Error('无法读取本机上传文件')) }
    request.onsuccess = () => {
      const file: unknown = request.result
      resolve(file instanceof File ? file : undefined)
    }
  })
}

export async function removeCachedUploadFiles(owner: string, task: string, indexes: Iterable<number>): Promise<void> {
  const database = await openUploads()
  const transaction = database.transaction(storeName, 'readwrite')
  const done = transactionDone(transaction)
  const store = transaction.objectStore(storeName)
  for (const index of indexes) store.delete([owner, task, index])
  await done
}
