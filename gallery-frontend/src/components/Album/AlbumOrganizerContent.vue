<script setup lang="ts">
import type { AlbumInfo } from '@/type/types'
import { thumbHashToDataURL } from 'thumbhash'

defineProps<{
  count: number
  mediaOnly: boolean
  narrow: boolean
  creating: boolean
  loading: boolean
  loadFailed: boolean
  saving: boolean
  canSubmit: boolean
  error: string
  groups: { label: string; albums: AlbumInfo[] }[]
  selected: string[]
  previews: { id: string; src: string }[]
}>()

const search = defineModel<string | null>('search', { required: true })
const name = defineModel<string>('name', { required: true })
const emit = defineEmits<{
  close: []
  back: []
  create: []
  retry: []
  toggle: [albumId: string]
  submit: []
}>()
</script>

<template>
  <v-card
    flat
    color="surface"
    :rounded="narrow ? 't-lg' : '0'"
    class="d-flex flex-column h-100"
    data-testid="album-organizer-surface"
  >
    <v-toolbar color="surface" class="px-3 flex-shrink-0" density="comfortable">
      <v-btn
        v-if="creating"
        icon="mdi-arrow-left"
        aria-label="返回相册列表"
        :disabled="saving"
        @click="emit('back')"
      />
      <v-toolbar-title id="album-organizer-title" tabindex="-1" class="font-weight-bold">
        {{ creating ? '新建相册' : '添加到相册' }}
      </v-toolbar-title>
      <v-btn icon="mdi-close" aria-label="关闭相册面板" :disabled="saving" @click="emit('close')" />
    </v-toolbar>

    <v-card-text class="overflow-y-auto px-4 pt-0 pb-4">
      <v-sheet class="mb-3 text-body-medium text-medium-emphasis">
        {{ creating && mediaOnly ? `将 ${count.toLocaleString()} 项添加到新相册` : `已选 ${count.toLocaleString()} 项` }}
      </v-sheet>
      <v-sheet v-if="!mediaOnly" class="mb-3 text-body-small text-medium-emphasis">
        添加范围为所选的照片和视频。
      </v-sheet>
      <v-alert v-if="error" class="mb-3" type="error" variant="tonal" density="compact">
        {{ error }}
      </v-alert>
      <template v-if="creating">
        <v-text-field
          v-model="name"
          label="相册名称"
          variant="outlined"
          density="comfortable"
          hide-details
          autocomplete="off"
          :disabled="saving"
          @keydown.enter.prevent="emit('submit')"
        />
        <v-row v-if="previews.length > 0" dense class="mt-4">
          <v-col v-for="preview in previews" :key="preview.id" cols="4">
            <v-img :src="preview.src" alt="" :aspect-ratio="1.15" cover rounded="lg" />
          </v-col>
        </v-row>
      </template>

      <template v-else>
        <v-text-field
          v-model="search"
          label="搜索相册"
          prepend-inner-icon="mdi-magnify"
          variant="outlined"
          density="comfortable"
          hide-details
          clearable
          autocomplete="off"
          :disabled="saving"
        />
        <v-btn
          class="my-2"
          color="primary"
          variant="text"
          prepend-icon="mdi-plus"
          :disabled="saving || count === 0"
          @click="emit('create')"
        >
          新建相册
        </v-btn>
        <v-progress-linear v-if="loading" indeterminate color="primary" aria-label="正在加载相册" />
        <v-alert v-else-if="loadFailed" type="error" variant="tonal" density="compact">
          无法加载相册。
          <template #append>
            <v-btn variant="text" size="small" @click="emit('retry')">重试</v-btn>
          </template>
        </v-alert>
        <v-empty-state
          v-else-if="groups.length === 0"
          :title="search?.trim() ? '没有匹配的相册' : '暂无相册'"
          icon="mdi-image-album"
          size="32"
          class="pa-4"
        />
        <v-list v-else density="comfortable" slim bg-color="transparent" class="pa-0">
          <template v-for="group in groups" :key="group.label">
            <v-list-subheader class="font-weight-medium">{{ group.label }}</v-list-subheader>
            <v-list-item
              v-for="album in group.albums"
              :key="album.albumId"
              rounded="lg"
              role="checkbox"
              :aria-checked="selected.includes(album.albumId)"
              :active="selected.includes(album.albumId)"
              :disabled="saving"
              color="primary"
              @click="emit('toggle', album.albumId)"
            >
              <template #prepend>
                <v-avatar
                  :image="album.thumbhash ? thumbHashToDataURL(album.thumbhash) : undefined"
                  :icon="album.thumbhash ? undefined : 'mdi-image-album'"
                  color="surface-light"
                  rounded="lg"
                  size="40"
                />
              </template>
              <v-list-item-title class="text-wrap text-break">{{ album.displayName }}</v-list-item-title>
              <template #append>
                <v-icon
                  :icon="selected.includes(album.albumId) ? 'mdi-checkbox-marked' : 'mdi-checkbox-blank-outline'"
                  aria-hidden="true"
                />
              </template>
            </v-list-item>
          </template>
        </v-list>
      </template>
    </v-card-text>

    <v-divider />
    <v-card-actions class="flex-shrink-0 px-4 py-3">
      <v-sheet v-if="!creating" class="text-body-small text-medium-emphasis" aria-live="polite">
        已选 {{ selected.length }} 个相册
      </v-sheet>
      <v-spacer v-if="!creating" />
      <v-btn
        color="primary"
        variant="flat"
        rounded="lg"
        :block="creating"
        :disabled="!canSubmit"
        :loading="saving"
        @click="emit('submit')"
      >
        {{ creating ? '创建并添加' : (mediaOnly ? `添加 ${count.toLocaleString()} 项` : '添加所选媒体') }}
      </v-btn>
    </v-card-actions>
  </v-card>
</template>
