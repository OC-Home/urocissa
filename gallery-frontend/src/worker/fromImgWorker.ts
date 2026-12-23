import { useImgStore } from '@/store/imgStore'
import { useDataStore } from '@/store/dataStore'
import { createHandler } from 'typesafe-agent-events'
import { fromImgWorker } from '@/worker/workerApi'
import { IsolationId, MessageColor } from '@type/types'
import { useMessageStore } from '@/store/messageStore'
import { useRedirectionStore } from '@/store/redirectionStore'
import { publishThumbnailElement } from '@/script/utils/thumbnailElementRegistry'
const workerHandlerMap = new Map<Worker, (e: MessageEvent) => void>()

export function handleImgWorker(imgWorker: Worker, isolationId: IsolationId) {
  const imgStore = useImgStore(isolationId)
  const dataStore = useDataStore(isolationId)
  const messageStore = useMessageStore('mainId')
  const redirectionStore = useRedirectionStore('mainId')

  function matchesCurrentResource(index: number, hash: string, cacheVersion: number): boolean {
    const item = dataStore.data.get(index)
    const currentHash = item?.type === 'album' ? item.cover : item?.id
    return currentHash === hash && item?.cacheVersion === cacheVersion
  }

  const handler = createHandler<typeof fromImgWorker>({
    smallImageProcessed({ index, url, hash, cacheVersion }) {
      if (!matchesCurrentResource(index, hash, cacheVersion)) {
        URL.revokeObjectURL(url)
        return
      }
      imgStore.setThumbnailUrl(index, url)
      publishThumbnailElement(isolationId, index, url)
    },
    imageProcessed({ index, url, hash, cacheVersion }) {
      if (!matchesCurrentResource(index, hash, cacheVersion)) {
        URL.revokeObjectURL(url)
        return
      }
      imgStore.setOriginalUrl(index, url)
    },
    unauthorized: async () => {
      await redirectionStore.redirectionToLogin()
    },
    notification: function (payload: { text: string; color: MessageColor }): void {
      messageStore.push(payload.text, payload.color)
    }
  })

  const messageHandler = (e: MessageEvent) => {
    handler(e.data as ReturnType<(typeof fromImgWorker)[keyof typeof fromImgWorker]>)
  }

  imgWorker.addEventListener('message', messageHandler)

  workerHandlerMap.set(imgWorker, messageHandler)
}

export function removeHandleImgWorkerReturn(dataWorker: Worker) {
  const messageHandler = workerHandlerMap.get(dataWorker)
  if (messageHandler) {
    dataWorker.removeEventListener('message', messageHandler)
    workerHandlerMap.delete(dataWorker)
  }
}
