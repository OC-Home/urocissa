import { useMessageStore } from '@/store/messageStore'
import { usePrefetchStore } from '@/store/prefetchStore'
import { useAlbumStore } from '@/store/albumStore'
import { useCollectionReloadStore } from '@/store/collectionReloadStore'
import { IsolationId } from '@/type/types'
import axios from 'axios'
import { tryWithMessageStore } from '@/script/utils/try_catch'
import type { SelectionInput } from '@/type/selection'
import { normalizeSelection } from '@/type/selection'
import {
  selectedCachedResourceIds,
  updateCachedResource
} from '@/script/utils/routeResourceCache'
export async function editAlbums(
  selectionInput: SelectionInput,
  addAlbumsArray: string[],
  removeAlbumsArray: string[],
  isolationId: IsolationId,
  requireMedia = false
): Promise<boolean> {
  if (addAlbumsArray.length === 0 && removeAlbumsArray.length === 0) return true
  const prefetchStore = usePrefetchStore(isolationId)
  const timestamp = prefetchStore.timestamp
  const messageStore = useMessageStore('mainId')
  const selection = normalizeSelection(selectionInput)
  const selectedIds = selectedCachedResourceIds(isolationId, selection)

  if (timestamp === null) {
    messageStore.error('图库数据尚未加载完成，无法编辑相册。')
    return false
  }

  const succeeded = await tryWithMessageStore('mainId', async () => {
    const response = await axios.put('/put/edit_album', {
      selection,
      addAlbumsArray,
      removeAlbumsArray,
      timestamp,
      ...(requireMedia ? { requireMedia } : {})
    })

    if (response.status === 200) {
      if (!requireMedia) messageStore.success('已更新相册。')
      return true
    } else {
      messageStore.error(`编辑相册失败（HTTP ${response.status}）。`)
      return false
    }
  })

  if (succeeded !== true) return false
  for (const resourceId of selectedIds) {
    updateCachedResource(resourceId, (data) => {
      if (data.type === 'album') return
      for (const albumId of addAlbumsArray) {
        if (!data.albums.includes(albumId)) data.albums.push(albumId)
      }
      data.albums = data.albums.filter((albumId) => !removeAlbumsArray.includes(albumId))
    })
  }
  useCollectionReloadStore('mainId').requestGalleryMutationRefresh()
  void useAlbumStore('mainId').refreshAlbums()
  return true
}
