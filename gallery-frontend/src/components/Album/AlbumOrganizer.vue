<script setup lang="ts">
import { computed, nextTick, shallowRef, watch } from 'vue'
import { useEventListener, useStorage } from '@vueuse/core'
import { useRoute } from 'vue-router'
import { useDisplay } from 'vuetify'
import { VBottomSheet, VNavigationDrawer } from 'vuetify/components'
import { editAlbums } from '@/api/editAlbums'
import { createNonEmptyAlbum } from '@/script/utils/createAlbums'
import { handlePriorityEscape } from '@/script/utils/priorityEscape'
import { useAlbumStore } from '@/store/albumStore'
import { useCollectionReloadStore } from '@/store/collectionReloadStore'
import { useCollectionStore } from '@/store/collectionStore'
import { useDataStore } from '@/store/dataStore'
import { useImgStore } from '@/store/imgStore'
import { useMessageStore } from '@/store/messageStore'
import { usePrefetchStore } from '@/store/prefetchStore'
import AlbumOrganizerContent from './AlbumOrganizerContent.vue'

const props = defineProps<{
  ready: boolean
  mediaOnly: boolean
}>()
const open = defineModel<boolean>({ required: true })
const saving = defineModel<boolean>('saving', { required: true })
const { smAndDown } = useDisplay()
const route = useRoute()
const albums = useAlbumStore('mainId')
const collection = useCollectionStore('mainId')
const prefetch = usePrefetchStore('mainId')
const reload = useCollectionReloadStore('mainId')
const data = useDataStore('mainId')
const images = useImgStore('mainId')
const messages = useMessageStore('mainId')

const recentIds = useStorage<string[]>('urocissa_recent_album_destinations', [])
const selected = shallowRef<string[]>([])
const search = shallowRef<string | null>('')
const name = shallowRef('')
const creating = shallowRef(false)
const loading = shallowRef(false)
const error = shallowRef('')

const count = computed(() => collection.selectedCount(prefetch.dataLength))
const selectedAlbums = computed(() => selected.value.filter((id) => albums.albums.has(id)))
const canSubmit = computed(() =>
  props.ready && count.value > 0 && !saving.value &&
  (creating.value ? name.value.trim() !== '' : selectedAlbums.value.length > 0)
)
const groups = computed(() => {
  const query = (search.value ?? '').trim().toLocaleLowerCase()
  const matches = [...albums.albums.values()]
    .filter((album) => album.displayName.toLocaleLowerCase().includes(query))
    .sort((left, right) => left.displayName.localeCompare(right.displayName, 'zh-Hans'))
  if (query !== '') return matches.length > 0 ? [{ label: '搜索结果', albums: matches }] : []

  const recent = recentIds.value.flatMap((id) => albums.albums.get(id) ?? [])
  const other = matches.filter((album) => !recentIds.value.includes(album.albumId))
  return [
    { label: '最近使用', albums: recent },
    { label: '全部相册', albums: other }
  ].filter((group) => group.albums.length > 0)
})

const previews = computed(() => {
  if (!creating.value) return []
  const result: { id: string; src: string }[] = []
  for (const [index, item] of data.data) {
    if (item.type === 'album' || !collection.isSelected(index)) continue
    const src = images.imgUrl.get(index) ?? item.thumbhashUrl
    if (src !== null) result.push({ id: item.id, src })
    if (result.length >= 3) break
  }
  return result
})

const surface = computed(() => smAndDown.value
  ? {
      component: VBottomSheet,
      props: {
        maxHeight: '85dvh',
        scrollable: true,
        persistent: saving.value,
        closeOnBack: false
      }
    }
  : {
      component: VNavigationDrawer,
      props: {
        location: 'end' as const,
        tag: 'aside',
        color: 'surface',
        width: 344,
        mobile: false,
        scrim: false,
        touchless: true,
        disableResizeWatcher: true
      }
    }
)

let returnFocus: HTMLElement | null = null

async function loadAlbums(): Promise<void> {
  loading.value = true
  try {
    await albums.fetchAlbums()
  } finally {
    loading.value = false
  }
}

function updateOpen(value: boolean): void {
  if (!saving.value) open.value = value
}

function switchView(create: boolean): void {
  creating.value = create
  error.value = ''
  if (!create) name.value = ''
}

function toggle(id: string): void {
  selected.value = selected.value.includes(id)
    ? selected.value.filter((item) => item !== id)
    : [...selected.value, id]
}

function remember(ids: string[]): void {
  recentIds.value = [...new Set([...ids, ...recentIds.value])].slice(0, 3)
}

async function submit(): Promise<void> {
  if (!open.value || !canSubmit.value) return
  const path = route.fullPath
  const snapshot = prefetch.snapshotRevision
  const selection = collection.descriptor()
  const destinations = selectedAlbums.value
  const create = creating.value
  error.value = ''
  saving.value = true
  try {
    if (create) {
      const id = await createNonEmptyAlbum(selection, 'mainId', name.value.trim())
      if (id === undefined) {
        error.value = '未能创建相册。请检查所选媒体后重试。'
        return
      }
      remember([id])
    } else {
      if (!await editAlbums(selection, destinations, [], 'mainId', true)) {
        error.value = '未能添加。请检查所选媒体和目标相册后重试。'
        return
      }
      remember(destinations)
      messages.success(`已将所选媒体添加到 ${destinations.length} 个相册。`)
      void albums.refreshAlbums()
    }

    open.value = false
    if (route.fullPath === path && prefetch.snapshotRevision === snapshot) collection.clearSelection()
    reload.requestMainCollectionReload()
  } finally {
    saving.value = false
  }
}

watch(open, async (isOpen) => {
  if (isOpen) {
    returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null
    void loadAlbums()
    await nextTick()
    if (!smAndDown.value && open.value) {
      document.getElementById('album-organizer-title')?.focus()
    }
  } else {
    switchView(false)
    selected.value = []
    search.value = ''
    const activator = returnFocus
    returnFocus = null
    await nextTick()
    if (activator?.isConnected === true) activator.focus()
  }
})

watch([() => route.fullPath, () => prefetch.snapshotRevision], () => { open.value = false })
watch(() => collection.editModeOn, (editing) => {
  if (!editing) open.value = false
})

useEventListener(window, 'keydown', (event: KeyboardEvent) => {
  if (!open.value || event.key !== 'Escape') return
  const overlay = event.target instanceof Element ? event.target.closest('.v-overlay--active') : null
  if (overlay !== null && overlay.querySelector('#album-organizer-title') === null) return
  handlePriorityEscape(event, () => { updateOpen(false) })
}, { capture: true })
</script>

<template>
  <component
    id="album-organizer"
    :is="surface.component"
    :model-value="open"
    v-bind="surface.props"
    aria-labelledby="album-organizer-title"
    @update:model-value="updateOpen"
  >
    <AlbumOrganizerContent
      v-if="open"
      v-model:search="search"
      v-model:name="name"
      :count="count"
      :media-only="mediaOnly"
      :narrow="smAndDown"
      :creating="creating"
      :loading="loading"
      :load-failed="!albums.fetched"
      :saving="saving"
      :can-submit="canSubmit"
      :error="error"
      :groups="groups"
      :selected="selectedAlbums"
      :previews="previews"
      @close="updateOpen(false)"
      @back="switchView(false)"
      @create="switchView(true)"
      @retry="loadAlbums"
      @toggle="toggle"
      @submit="submit"
    />
  </component>
</template>
