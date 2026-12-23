<script setup lang="ts">
import { computed, ref, onMounted, watch } from 'vue'
import { logout } from '@/store/session'
import { useRoute } from 'vue-router'
import { useDisplay } from 'vuetify'
import SavedSearchSection from '@/components/SavedSearch/SavedSearchSection.vue'
import { useSavedSearchStore } from '@/store/savedSearchStore'
import { useCollectionStore } from '@/store/collectionStore'
import GalleryBrand from './GalleryBrand.vue'
import { galleryNavigation } from './navigation'

const { smAndDown } = useDisplay()
const moreOpen = ref(false)
const route = useRoute()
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
          @click="moreOpen = false"
        >
          <template #title>
            <v-list-item-title class="text-body-large">{{ item.title }}</v-list-item-title>
          </template>
        </v-list-item>
      </template>
    </v-list>
    <SavedSearchSection v-if="savedSearchStore.searches.length" />
    <template #append>
      <v-list nav slim bg-color="transparent" class="pa-3">
        <v-list-item
          to="/android"
          prepend-icon="mdi-android"
          title="Android 下载"
          rounded="lg"
          @click="moreOpen = false"
        />
        <v-list-item
          to="/account/android-releases"
          prepend-icon="mdi-package-variant-closed"
          title="Android 版本管理"
          rounded="lg"
          @click="moreOpen = false"
        />
        <v-list-item
          to="/certificates"
          prepend-icon="mdi-certificate-outline"
          title="HTTPS 证书"
          rounded="lg"
          @click="moreOpen = false"
        />
        <v-divider class="my-2" />
        <v-list-item
          to="/account"
          :active="route.name === 'account'"
          prepend-icon="mdi-account-group-outline"
          title="账号管理"
          rounded="lg"
          color="primary"
          @click="moreOpen = false"
        />
        <v-list-item
          v-if="smAndDown"
          prepend-icon="mdi-logout"
          title="退出登录"
          rounded="lg"
          @click="logout"
        />
        <v-list-item
          to="/setting"
          prepend-icon="mdi-cog-outline"
          title="设置"
          rounded="lg"
          color="primary"
          @click="moreOpen = false"
        />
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
