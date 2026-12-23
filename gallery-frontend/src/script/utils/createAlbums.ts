import axios from 'axios'
import { useMessageStore } from '@/store/messageStore'
import { useAlbumStore } from '@/store/albumStore'
import { GalleryAlbum, IsolationId } from '@type/types'
import { usePrefetchStore } from '@/store/prefetchStore'
import { tryWithMessageStore } from './try_catch'
import type { SelectionInput } from '@/type/selection'
import { normalizeSelection } from '@/type/selection'
import { selectedCachedResourceIds, updateCachedResource } from './routeResourceCache'
import { useDataStore } from '@/store/dataStore'
import { useCollectionReloadStore } from '@/store/collectionReloadStore'

export async function createNonEmptyAlbum(
  elementsIndex: SelectionInput,
  isolationId: IsolationId,
  title: string | null = null
): Promise<string | undefined> {
  const albumStore = useAlbumStore('mainId')
  const prefetchStore = usePrefetchStore(isolationId)
  const selection = normalizeSelection(elementsIndex)
  const selectedIds = selectedCachedResourceIds(isolationId, selection)

  return await tryWithMessageStore('mainId', async () => {
    const createNonEmptyAlbumData = {
      title,
      selection,
      timestamp: prefetchStore.timestamp,
      ...(title !== null ? { requireMedia: true } : {})
    }

    const response = await axios.post<string>(
      '/post/create_non_empty_album',
      createNonEmptyAlbumData,
      {
        headers: {
          'Content-Type': 'application/json'
        }
      }
    )

    const messageStore = useMessageStore('mainId')
    messageStore.success(title === null ? '已创建相册。' : `已创建「${title}」并添加所选媒体。`)

    const newAlbumId = response.data
    for (const resourceId of selectedIds) {
      updateCachedResource(resourceId, (data) => {
        if (data.type !== 'album' && !data.albums.includes(newAlbumId)) data.albums.push(newAlbumId)
      })
    }
    useCollectionReloadStore('mainId').requestGalleryMutationRefresh()
    await albumStore.refreshAlbums()
    return newAlbumId
  })
}

export async function createEmptyAlbum(): Promise<string | undefined> {
  const albumStore = useAlbumStore('mainId')

  return await tryWithMessageStore('mainId', async () => {
    const response = await axios.post<string>('/post/create_empty_album', {
      headers: {
        'Content-Type': 'application/json'
      }
    })

    const messageStore = useMessageStore('mainId')
    messageStore.success('已创建相册。')

    const newAlbumId = response.data
    useCollectionReloadStore('mainId').requestGalleryMutationRefresh()
    await albumStore.refreshAlbums()
    return newAlbumId
  })
}

export async function editTitle(
  album: GalleryAlbum,
  titleModelValue: string,
  isolationId: IsolationId = 'mainId'
) {
  const albumStore = useAlbumStore('mainId')

  if ((album.title ?? '') !== titleModelValue) {
    const id = album.id
    const title = titleModelValue === '' ? null : titleModelValue
    await axios.put('/put/set_album_title', {
      albumId: id,
      title: title
    })
    const albumInfo = albumStore.albums.get(id)

    if (albumInfo) {
      albumInfo.albumName = title
      albumInfo.displayName = albumInfo.albumName ?? '未命名相册'
    }
    const sourceStore = useDataStore(isolationId)
    const sourceIndex = sourceStore.hashMapData.get(id)
    const sourceData =
      sourceIndex === undefined ? undefined : sourceStore.data.get(sourceIndex)
    if (sourceData?.type === 'album') sourceData.title = title
    updateCachedResource(id, (data) => {
      if (data.type === 'album') data.title = title
    })
    useCollectionReloadStore('mainId').requestGalleryMutationRefresh()
  }
}
