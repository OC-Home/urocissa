<script setup lang="ts">
import { useTheme } from 'vuetify'
import ThumbnailSize from './ThumbnailSize.vue'
import { useConstStore } from '@/store/constStore'

const settings = useConstStore('mainId')
const theme = useTheme()
const themes = [
  { value: 'light', title: '浅色', icon: 'mdi-weather-sunny' },
  { value: 'dark', title: '深色', icon: 'mdi-weather-night' },
  { value: 'system', title: '跟随系统', icon: 'mdi-monitor' }
] as const
const switches = [
  { key: 'showFilenameChip', title: '显示文件名', update: (v: boolean) => settings.updateShowFilenameChip(v) },
  { key: 'limitRatio', title: '裁剪过长或过宽的缩略图', update: (v: boolean) => settings.updateLimitRation(v) },
  { key: 'viewBarOverlay', title: '查看照片时悬浮显示工具栏', update: (v: boolean) => settings.updateViewBarOverlay(v) }
] as const

async function changeTheme(value: typeof settings.theme) {
  await theme.change(value)
  await settings.updateTheme(value)
}
</script>

<template>
  <v-row density="comfortable">
    <v-col cols="12" lg="6">
      <v-list border rounded="lg" bg-color="transparent">
        <v-list-subheader>外观</v-list-subheader>
        <v-list-item>
          <v-btn-toggle
            class="w-100"
            density="comfortable"
            rounded="lg"
            variant="outlined"
            color="primary"
            mandatory
            :model-value="settings.theme"
            @update:model-value="changeTheme"
          >
            <v-btn
              v-for="mode in themes"
              :key="mode.value"
              :value="mode.value"
              class="flex-grow-1 px-2"
              min-width="0"
            >
              <v-icon :icon="mode.icon" class="me-2 d-none d-sm-flex" />{{ mode.title }}
            </v-btn>
          </v-btn-toggle>
        </v-list-item>
        <v-divider class="my-3" />
        <ThumbnailSize />
      </v-list>
    </v-col>
    <v-col cols="12" lg="6">
      <v-list border rounded="lg" bg-color="transparent">
        <v-list-subheader>照片浏览</v-list-subheader>
        <template v-for="(option, index) in switches" :key="option.key">
          <v-divider v-if="index" />
          <v-list-item :title="option.title" @click="option.update(!settings[option.key])">
            <template #append>
              <v-switch
                :model-value="settings[option.key]"
                :aria-label="option.title"
                inset
                color="primary"
                hide-details
                @click.stop
                @update:model-value="option.update(!!$event)"
              />
            </template>
          </v-list-item>
        </template>
      </v-list>
    </v-col>
  </v-row>
</template>
