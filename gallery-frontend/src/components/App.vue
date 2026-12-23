<script setup lang="ts">
import { session, connectionError, logoutFailed, logout } from '@/store/session'
import { useRoute } from 'vue-router'
import { computed, onBeforeMount } from 'vue'
import { useScrollbarStore } from '@/store/scrollbarStore'
import { useMessageStore } from '@/store/messageStore'
import DropZoneModal from './Modal/DropZoneModal.vue'
import { useConstStore } from '@/store/constStore'
import isMobile from 'is-mobile'
import { useConfigStore } from '@/store/configStore'
import EditTagsModal from '@/components/Modal/EditTagsModal.vue'
import EditBatchTagsModal from '@/components/Modal/EditBatchTagsModal.vue'
import UploadModal from '@/components/Modal/UploadModal.vue'
import EditAlbumsModal from '@/components/Modal/EditAlbumsModal.vue'
import EditBatchAlbumsModal from '@/components/Modal/EditBatchAlbumsModal.vue'
import HomeMainBar from '@/components/NavBar/HomeBars/HomeMainBar.vue'
import Drawer from '@/components/Page/PageLayout/Drawer.vue'
import ReindexModal from '@/components/Modal/Reindex/ReindexModal.vue'
import EditTimestampModal from '@/components/Modal/Timestamp/EditTimestampModal.vue'
import { useModalStore } from '@/store/modalStore'
import { createRootRouteKey } from '@/route/rootRouteKey'

const modalStore = useModalStore('mainId')
const scrollbarStore = useScrollbarStore('mainId')
const scrollbarStoreInsideAlbum = useScrollbarStore('subId')
const messageStore = useMessageStore('mainId')
const constStore = useConstStore('mainId')
const configStore = useConfigStore('mainId')
const route = useRoute()

const showNavigation = computed(() => {
  const page = route.meta.baseName
  return route.matched.length > 0 && page !== 'share' && page !== 'login'
})

// Gallery filters share one host. Login and public shares own their layout.
const routeKey = computed(() => {
  return createRootRouteKey({
    baseName: route.meta.baseName,
    concurrencyNumber: constStore.concurrencyNumber
  })
})

onBeforeMount(async () => {
  configStore.isMobile = isMobile()
  await constStore.loadSubRowHeightScale()
  await constStore.loadLimitRation()
  await constStore.loadShowInfo()
  await constStore.loadConcurrencyNumber()
  await constStore.loadShowFilenameChip()
})

function retryConnection() {
  window.location.reload()
}
</script>

<template>
  <v-app
    :class="{ 'no-select': scrollbarStore.isDragging || scrollbarStoreInsideAlbum.isDragging }"
    @dragstart.prevent
    @dragover.prevent
    @drop.prevent
  >
    <v-main v-if="route.meta.publicDownload === true" class="h-screen overflow-y-auto">
      <router-view />
    </v-main>
    <v-main v-else-if="logoutFailed || connectionError" class="d-flex align-center justify-center">
      <v-empty-state
        icon="mdi-cloud-off-outline"
        :title="logoutFailed ? '未能确认退出登录' : '暂时无法验证登录状态'"
        action-text="重试"
        @click:action="logoutFailed ? logout() : retryConnection()"
      />
    </v-main>
    <v-main v-else-if="!session" class="h-screen">
      <router-view v-if="route.name === 'login'" />
    </v-main>
    <template v-else>
      <Drawer v-if="showNavigation" />
      <v-main class="h-screen">
        <DropZoneModal v-if="!configStore.isMobile" />
        <v-sheet v-if="showNavigation" class="d-flex flex-column h-100">
          <HomeMainBar />
          <v-sheet class="flex-grow-1 min-h-0">
            <router-view :key="routeKey" />
          </v-sheet>
        </v-sheet>
        <router-view v-else :key="routeKey" />
      </v-main>
      <!-- Keep persistent snackbars out of the overlay stack so ESC reaches active overlays. -->
      <v-snackbar-queue
        v-model="messageStore.queue"
        timeout="2500"
        :close-on-back="false"
        :_disable-global-stack="true"
      />
      <EditTagsModal v-if="modalStore.showEditTagsModal" />
      <EditAlbumsModal v-if="modalStore.showEditAlbumsModal" />
      <EditBatchTagsModal v-if="modalStore.showBatchEditTagsModal" />
      <EditBatchAlbumsModal v-if="modalStore.showBatchEditAlbumsModal" />
      <UploadModal v-if="modalStore.showUploadModal && route.name !== 'upload'" />
      <ReindexModal />
      <EditTimestampModal v-if="modalStore.timestampContext !== null" />
    </template>
  </v-app>
</template>

<style>
/* Disable native dragging on common elements across the app */
img,
a,
svg,
video,
canvas {
  -webkit-user-drag: none;
}

/* Disable text selection only while dragging: applied to the root node with .no-select */
.no-select,
.no-select * {
  user-select: none !important;
  -webkit-user-select: none !important; /* Safari */
  -moz-user-select: none !important; /* Firefox */
  -webkit-touch-callout: none; /* iOS long-press menu */
}

/* Always allow selection for input elements (including Vuetify structures) */
input,
textarea,
[contenteditable='true'],
.v-field__input,
.v-field__input input,
.v-input input,
.v-text-field input {
  user-select: text !important;
  -webkit-user-select: text !important;
  -moz-user-select: text !important;
}

/* Explicitly prevent images and videos from being selectable */
img,
video {
  user-select: none !important;
  -webkit-user-select: none !important;
  -moz-user-select: none !important;
}
</style>
