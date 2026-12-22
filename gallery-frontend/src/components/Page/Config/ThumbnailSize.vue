<script setup lang="ts">
import { ref, watch } from 'vue'
import { useConstStore } from '@/store/constStore'

const settings = useConstStore('mainId')
const size = ref(settings.subRowHeightScale)
const dragging = ref(false)

watch(() => settings.subRowHeightScale, value => { size.value = value })

function update(value: number) {
  size.value = Math.min(450, Math.max(250, value))
  if (!dragging.value && size.value !== settings.subRowHeightScale) {
    void settings.updateSubRowHeightScale(size.value)
  }
}

function commit(value: number) {
  dragging.value = false
  update(value)
}
</script>

<template>
  <v-list-item title="缩略图大小">
    <v-slider
      :model-value="size"
      :min="250"
      :max="450"
      :step="10"
      hide-details
      thumb-size="16"
      color="primary"
      aria-label="缩略图大小"
      prepend-icon="mdi-minus"
      append-icon="mdi-plus"
      @start="dragging = true"
      @end="commit"
      @update:model-value="update"
      @click:prepend="update(size - 10)"
      @click:append="update(size + 10)"
    />
  </v-list-item>
</template>
