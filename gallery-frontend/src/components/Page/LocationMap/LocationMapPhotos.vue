<script setup lang="ts">
import type { MapPhoto } from '@/api/location'
import { useConfigStore } from '@/store/configStore'
import { getAdminThumbnailSrc } from '@/script/utils/thumbnail'

defineProps<{ photos: MapPhoto[]; total: number; page: number; pageSize: number; loading: boolean }>()
const emit = defineEmits<{ page: [page: number] }>()
const config = useConfigStore('mainId')
</script>

<template>
  <v-card flat border rounded="lg">
    <v-card-item :title="`媒体 · ${total.toLocaleString('zh-CN')} 项`" />
    <v-divider />
    <v-empty-state
      v-if="photos.length === 0"
      icon="mdi-image-off-outline"
      title="暂无符合条件的媒体"
    />
    <v-card-text v-else>
      <v-row density="comfortable">
        <v-col v-for="photo in photos" :key="photo.id" cols="6" sm="4">
          <v-card
            flat
            border
            rounded="lg"
            :to="{ name: 'allViewPage', params: { hash: photo.id } }"
            :aria-label="photo.name"
          >
            <v-img
              v-if="!config.disableImg"
              :src="getAdminThumbnailSrc(photo.id, photo.cacheVersion)"
              :alt="photo.name"
              :aspect-ratio="1"
              cover
              class="bg-surface-light"
            >
              <template #error>
                <v-sheet color="transparent" class="d-flex align-center justify-center h-100">
                  <v-icon icon="mdi-image-off-outline" />
                </v-sheet>
              </template>
            </v-img>
            <v-card-item
              :prepend-icon="photo.mediaType === 'video' ? 'mdi-play-box-outline' : undefined"
              density="compact"
              class="pa-2"
            >
              <v-card-title class="text-body-small text-truncate" :title="photo.name">{{ photo.name }}</v-card-title>
            </v-card-item>
          </v-card>
        </v-col>
      </v-row>
      <v-pagination
        v-if="total > pageSize"
        :model-value="page"
        :length="Math.ceil(total / pageSize)"
        :total-visible="3"
        :disabled="loading"
        density="comfortable"
        aria-label="地点媒体分页"
        @update:model-value="emit('page', $event)"
      />
    </v-card-text>
  </v-card>
</template>
