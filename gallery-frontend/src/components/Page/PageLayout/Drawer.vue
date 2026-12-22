<script setup lang="ts">
import { computed, ref, onMounted, watch } from 'vue'
import { useRoute } from 'vue-router'
import { useDisplay } from 'vuetify'
import SavedSearchSection from '@/components/SavedSearch/SavedSearchSection.vue'
import { useInitializedStore } from '@/store/initializedStore'
import { useModalStore } from '@/store/modalStore'
import { useSavedSearchStore } from '@/store/savedSearchStore'
import { useCollectionStore } from '@/store/collectionStore'
import GalleryBrand from './GalleryBrand.vue'
import { galleryNavigation } from './navigation'

const { smAndDown } = useDisplay()
const moreOpen = ref(false)
const route = useRoute()
const modalStore = useModalStore('mainId')
const initializedStore = useInitializedStore('mainId')
const collectionStore = useCollectionStore('mainId')
const savedSearchStore = useSavedSearchStore()
const tabs = galleryNavigation.slice(0, 4)

const activeTab = computed(() => {
  const current = tabs.find(tab => tab.name === route.meta.baseName)
  return moreOpen.value ? 'more' : current?.name ?? 'more'
})

watch(smAndDown, () => {
  moreOpen.value = false
})
onMounted(() => {
  void savedSearchStore.loadOnce()
})

function openSettings() {
  moreOpen.value = false
  modalStore.showSettingModal = true
}
</script>

<template>
  <v-navigation-drawer
    :key="String(smAndDown)"
    :model-value="!smAndDown || moreOpen"
    :permanent="!smAndDown"
    :temporary="smAndDown"
    :mobile="smAndDown"
    touchless
    width="224"
    class="no-select gallery-drawer"
    @update:model-value="moreOpen = smAndDown && $event"
  >
    <template #prepend>
      <v-toolbar color="transparent" height="72" class="px-4">
        <GalleryBrand />
      </v-toolbar>
    </template>
    <v-list nav slim bg-color="transparent" active-color="primary" class="px-3">
      <template v-for="item in galleryNavigation" :key="item.name">
        <v-divider v-if="item.name === 'links'" class="my-3" />
        <v-list-item
          :to="{ name: item.name }"
          :prepend-icon="item.icon"
          class="px-3"
          rounded="lg"
          :disabled="!initializedStore.initialized"
          @click="moreOpen = false"
        >
          <template #title>
            <v-list-item-title class="text-body-large">{{ item.title }}</v-list-item-title>
          </template>
        </v-list-item>
      </template>
    </v-list>
    <SavedSearchSection
      v-if="savedSearchStore.searches.length"
      :disabled="!initializedStore.initialized"
    />
    <template #append>
      <v-list nav slim bg-color="transparent" class="pa-3">
        <v-list-item to="/config" prepend-icon="mdi-server-outline" title="服务器配置" rounded="lg" />
        <v-list-item prepend-icon="mdi-cog-outline" title="设置" rounded="lg" @click="openSettings" />
      </v-list>
    </template>
  </v-navigation-drawer>

  <v-bottom-navigation
    v-if="smAndDown && !collectionStore.editModeOn"
    :model-value="activeTab"
    color="primary"
    grow
    height="64"
    elevation="0"
    class="border-t"
    tag="nav"
    aria-label="图库导航"
  >
    <v-btn
      v-for="item in tabs"
      :key="item.name"
      :value="item.name"
      :to="{ name: item.name }"
      class="text-label-medium"
      min-width="0"
    >
      <v-icon :icon="item.icon" size="23" />
      {{ item.title }}
    </v-btn>
    <v-btn value="more" class="text-label-medium" min-width="0" @click="moreOpen = true">
      <v-icon icon="mdi-dots-horizontal" size="23" />
      更多
    </v-btn>
  </v-bottom-navigation>
</template>

<style scoped>
.gallery-drawer {
  background: color-mix(in srgb, rgb(var(--v-theme-primary)) 4%, rgb(var(--v-theme-surface)));
}
</style>
