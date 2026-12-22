<script setup lang="ts">
import { computed, ref, onMounted, onBeforeUnmount } from 'vue'
import { useClipboard } from '@vueuse/core'
import EditShareModal from '@/components/Modal/EditShareModal.vue'
import ShareDeleteConfirmModal from '@/components/Modal/ShareDeleteConfirmModal.vue'

import { useInitializedStore } from '@/store/initializedStore'
import { useAlbumStore } from '@/store/albumStore'
import { useModalStore } from '@/store/modalStore'
import { useMessageStore } from '@/store/messageStore'
import type { EditShareData } from '@/type/types'
import { ShareSchema } from '@/type/schemas'
import PageTemplate from './PageLayout/PageTemplate.vue'

const initializedStore = useInitializedStore('mainId')
const albumStore = useAlbumStore('mainId')
const modalStore = useModalStore('mainId')
const messageStore = useMessageStore('mainId')

const locationOrigin = window.location.origin
const { copy } = useClipboard()

const currentEditShareData = ref<EditShareData | null>(null)
const currentDeleteShareData = ref<EditShareData | null>(null)

const headers = [
  { title: '相册', key: 'data-table-group', sortable: false },
  {
    title: '说明',
    key: 'share.description',
    maxWidth: '240px',
    nowrap: true
  },
  { title: '密码', key: 'share.password' },
  { title: '到期时间', key: 'share.exp', nowrap: true },
  { title: '允许下载', key: 'share.showDownload' },
  { title: '允许上传', key: 'share.showUpload' },
  { title: '元数据', key: 'share.showMetadata' },
  { title: '操作', key: 'actions', sortable: false }
]

const tableItems = computed<EditShareData[]>(() => {
  const arr: EditShareData[] = []
  for (const album of albumStore.albums.values()) {
    for (const [, share] of album.shareList) {
      const validatedShare = ShareSchema.parse(share)
      arr.push({ albumId: album.albumId, displayName: album.albumName ?? '未命名相册', share: validatedShare })
    }
  }
  return arr
})

function clickEditShare(data: EditShareData) {
  currentEditShareData.value = data
  modalStore.showEditShareModal = true
}

function openDeleteConfirm(data: EditShareData) {
  currentDeleteShareData.value = data
  modalStore.showDeleteShareModal = true
}

async function performCopy(item: EditShareData) {
  await copy(`${locationOrigin}/share/${item.albumId}-${item.share.url}`)
  messageStore.success('分享链接已复制')
}

function formatExpiration(exp: number): string {
  const date = new Date(exp * 1000)
  return date.toLocaleString('zh-CN')
}

const loading = ref(!albumStore.fetched)

async function loadAlbums() {
  if (albumStore.fetched) return
  loading.value = true
  try {
    await albumStore.fetchAlbums()
  } finally {
    loading.value = false
  }
}

onMounted(() => {
  initializedStore.initialized = true
  void loadAlbums()
})

onBeforeUnmount(() => {
  initializedStore.initialized = false
})
</script>

<template>
  <PageTemplate
    preset="card"
    width="full"
    :fill-height="true"
    :card-class="['w-100', 'h-100', 'overflow-hidden']"
  >
    <template #overlay>
      <EditShareModal
        v-if="modalStore.showEditShareModal && currentEditShareData"
        :edit-share-data="currentEditShareData"
      />

      <ShareDeleteConfirmModal
        v-if="modalStore.showDeleteShareModal && currentDeleteShareData"
        :delete-share-data="currentDeleteShareData"
      />
    </template>

    <template #content>
      <v-alert v-if="!loading && !albumStore.fetched" type="error" variant="tonal" title="分享链接加载失败">
        <template #append>
          <v-btn variant="text" @click="loadAlbums">重试</v-btn>
        </template>
      </v-alert>
      <v-data-table
        v-else
        :loading="loading"
        no-data-text="暂无分享链接"
        open-all
        mobile-breakpoint="lg"
        fixed-header
        :headers="headers"
        :items="tableItems"
        :group-by="[{ key: 'albumId' }]"
        item-value="share.url"
        :items-per-page="25"
        :hide-default-footer="tableItems.length <= 10"
        :sort-by="[{ key: 'share.url', order: 'asc' }]"
        class="h-100 border rounded-lg"
      >
        <template #[`item.data-table-group`]="{ item }">
          <v-sheet class="d-lg-none text-truncate" color="transparent">{{ item.displayName }}</v-sheet>
        </template>
        <!-- Description with tooltip -->
        <template #[`item.share.description`]="{ item }">
          <v-tooltip location="top" :open-on-click="true">
            <template #activator="{ props }">
              <v-sheet v-bind="props" color="transparent" class="text-truncate">
                {{ item.share.description }}
              </v-sheet>
            </template>
            {{ item.share.description }}
          </v-tooltip>
        </template>

        <!-- Password -->
        <template #[`item.share.password`]="{ item }">
          <v-icon
            role="img"
            :aria-label="item.share.password ? '是' : '否'"
            :icon="item.share.password ? 'mdi-check' : 'mdi-close'"
            :color="item.share.password ? 'success' : 'medium-emphasis'"
          />
        </template>

        <!-- Expiration -->
        <template #[`item.share.exp`]="{ item }">
          <template v-if="item.share.exp === 0">永不过期</template>
          <v-sheet v-else-if="item.share.exp * 1000 < Date.now()" color="transparent" class="text-error">已过期</v-sheet>
          <template v-else>{{ formatExpiration(item.share.exp) }}</template>
        </template>

        <!-- Allow Download -->
        <template #[`item.share.showDownload`]="{ item }">
          <v-icon
            role="img"
            :aria-label="item.share.showDownload ? '是' : '否'"
            :icon="item.share.showDownload ? 'mdi-check' : 'mdi-close'"
            :color="item.share.showDownload ? 'success' : 'medium-emphasis'"
          />
        </template>

        <!-- Allow Upload -->
        <template #[`item.share.showUpload`]="{ item }">
          <v-icon
            role="img"
            :aria-label="item.share.showUpload ? '是' : '否'"
            :icon="item.share.showUpload ? 'mdi-check' : 'mdi-close'"
            :color="item.share.showUpload ? 'success' : 'medium-emphasis'"
          />
        </template>

        <!-- Show Metadata -->
        <template #[`item.share.showMetadata`]="{ item }">
          <v-icon
            role="img"
            :aria-label="item.share.showMetadata ? '是' : '否'"
            :icon="item.share.showMetadata ? 'mdi-check' : 'mdi-close'"
            :color="item.share.showMetadata ? 'success' : 'medium-emphasis'"
          />
        </template>

        <!-- Actions -->
        <template #[`item.actions`]="{ item }">
          <v-sheet color="transparent" class="d-flex flex-row justify-center ga-1">
            <v-btn
              icon="mdi-delete"
              aria-label="删除分享链接"
              color="error"
              variant="text"
              size="small"
              @click="openDeleteConfirm(item)"
            />
            <v-btn
              icon="mdi-pencil"
              aria-label="编辑分享链接"
              variant="text"
              size="small"
              @click="clickEditShare(item)"
            />
            <v-btn
              icon="mdi-open-in-new"
              variant="text"
              size="small"
              aria-label="打开分享链接"
              :href="`${locationOrigin}/share/${item.albumId}-${item.share.url}`"
              target="_blank"
              tag="a"
            />
            <v-btn icon="mdi-content-copy" aria-label="复制分享链接" variant="text" size="small" @click="performCopy(item)" />
          </v-sheet>
        </template>

        <!-- Group header -->
        <template #group-header="{ item, columns, toggleGroup, isGroupOpen }">
          <tr>
            <td :colspan="columns.length">
              <v-sheet color="transparent" class="d-flex align-center">
                <v-btn
                  :icon="isGroupOpen(item) ? '$expand' : '$next'"
                  color="medium-emphasis"
                  density="comfortable"
                  size="small"
                  variant="outlined"
                  :aria-label="isGroupOpen(item) ? '折叠相册' : '展开相册'"
                  @click="toggleGroup(item)"
                />
                <v-sheet color="transparent" class="ms-4 font-weight-bold text-truncate">
                  {{ albumStore.albums.get(item.value)?.albumName ?? '未命名相册' }}
                </v-sheet>
                <v-btn
                  icon="mdi-open-in-new"
                  variant="text"
                  size="small"
                  class="ms-2"
                  aria-label="打开相册"
                  :href="`${locationOrigin}/albums/view/${item.value}/read`"
                  target="_blank"
                  tag="a"
                />
              </v-sheet>
            </td>
          </tr>
        </template>
      </v-data-table>
    </template>
  </PageTemplate>
</template>
