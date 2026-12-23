<script setup lang="ts">
import type { AlbumInfo } from '@type/types'

defineProps<{
  albums: readonly AlbumInfo[]
  tagSuggestions: readonly string[]
  concurrency: number
  savingConcurrency: boolean
  canConfigure: boolean
  creating: boolean
  readOnly: boolean
}>()

const presignedAlbumIds = defineModel<string[]>('presignedAlbumIds', { required: true })
const presignedTags = defineModel<string[]>('presignedTags', { required: true })

const emit = defineEmits<{
  addFiles: []
  changeConcurrency: [value: number]
  showFormats: []
}>()

const concurrencyOptions = Array.from({ length: 18 }, (_, index) => index + 3)
</script>

<template>
  <v-sheet class="flex-shrink-0 border-b">
    <v-sheet max-width="900" class="px-4 pt-3 pb-2">
      <v-sheet class="text-body-medium font-weight-medium text-medium-emphasis mb-2">上传选项</v-sheet>

      <v-row class="ma-0" density="comfortable">
        <v-col cols="12" sm="6" class="pa-0 pr-sm-2 pb-2">
          <v-autocomplete
            v-model="presignedAlbumIds"
            :items="albums"
            item-title="displayName"
            item-value="albumId"
            label="添加到相册"
            density="compact"
            variant="outlined"
            clearable
            multiple
            chips
            closable-chips
            :hide-no-data="false"
            menu-icon="mdi-menu-down"
            no-data-text="暂无相册"
            hide-details
            autocomplete="off"
          />
        </v-col>

        <v-col cols="12" sm="6" class="pa-0 pl-sm-2 pb-2">
          <v-combobox
            v-model="presignedTags"
            :items="tagSuggestions"
            label="添加标签"
            density="compact"
            variant="outlined"
            clearable
            multiple
            chips
            closable-chips
            :hide-no-data="false"
            menu-icon="mdi-menu-down"
            no-data-text="暂无标签"
            hide-details
            autocomplete="off"
          />
        </v-col>
      </v-row>

      <v-row v-if="canConfigure" class="ma-0" density="comfortable">
        <v-col cols="12" sm="6" class="pa-0 pr-sm-2 pb-2">
          <v-select
            :model-value="concurrency"
            :items="concurrencyOptions"
            label="同时上传文件数"
            variant="outlined"
            density="compact"
            :loading="savingConcurrency"
            :disabled="savingConcurrency"
            hide-details
            @update:model-value="emit('changeConcurrency', $event)"
          />
        </v-col>
      </v-row>
    </v-sheet>

    <v-sheet class="d-flex align-center flex-wrap ga-2 px-4 py-2">
      <v-btn
        color="primary"
        variant="flat"
        prepend-icon="mdi-plus"
        class="text-none"
        data-testid="upload-add-files"
        :loading="creating"
        :disabled="readOnly || !canConfigure"
        @click="emit('addFiles')"
      >
        选择文件
      </v-btn>

      <v-spacer />

      <v-btn
        variant="text"
        prepend-icon="mdi-file-question-outline"
        class="text-none"
        @click="emit('showFormats')"
      >
        支持的格式
      </v-btn>
    </v-sheet>
  </v-sheet>
</template>
