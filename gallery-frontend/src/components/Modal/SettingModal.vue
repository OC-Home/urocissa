<script setup lang="ts">
import { useTheme } from 'vuetify'
import { useModalStore } from '@/store/modalStore'
import { useInitializedStore } from '@/store/initializedStore'
import { useConstStore } from '@/store/constStore'

const modal = useModalStore('mainId')
const initializedStore = useInitializedStore('mainId')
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
  <v-dialog id="setting-modal" v-model="modal.showSettingModal" max-width="480" scrollable>
    <v-card rounded="lg">
      <v-toolbar color="transparent" title="显示设置" class="px-2">
        <v-btn icon="mdi-close" aria-label="关闭设置" @click="modal.showSettingModal = false" />
      </v-toolbar>
      <v-card-text class="pa-4 pt-0">
        <v-list border rounded="lg" bg-color="transparent" lines="one">
          <v-list-item title="外观">
            <v-btn-toggle
              class="my-3 w-100" density="comfortable" rounded="lg" variant="outlined"
              color="primary" mandatory :model-value="settings.theme" @update:model-value="changeTheme">
              <v-btn v-for="mode in themes" :key="mode.value" :value="mode.value" class="flex-grow-1 px-2" min-width="0">
                <v-icon :icon="mode.icon" class="me-2 d-none d-sm-flex" />{{ mode.title }}
              </v-btn>
            </v-btn-toggle>
          </v-list-item>
          <v-divider />
          <v-list-item class="pt-3" title="缩略图大小">
            <v-slider
              :model-value="settings.subRowHeightScale" :min="250" :max="450" :step="10"
              :disabled="!initializedStore.initialized" hide-details thumb-size="16" color="primary"
              aria-label="缩略图大小" prepend-icon="mdi-minus" append-icon="mdi-plus"
              @update:model-value="settings.updateSubRowHeightScale"
              @click:prepend="settings.updateSubRowHeightScale(Math.max(250, settings.subRowHeightScale - 10))"
              @click:append="settings.updateSubRowHeightScale(Math.min(450, settings.subRowHeightScale + 10))" />
          </v-list-item>
          <template v-for="option in switches" :key="option.key">
            <v-divider />
            <v-list-item
              :title="option.title" lines="two" :disabled="!initializedStore.initialized"
              @click="option.update(!settings[option.key])">
              <template #append>
                <v-switch
                  :model-value="settings[option.key]" :aria-label="option.title" inset color="primary" hide-details
                  :disabled="!initializedStore.initialized" @click.stop @update:model-value="option.update(!!$event)" />
              </template>
            </v-list-item>
          </template>
        </v-list>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>
