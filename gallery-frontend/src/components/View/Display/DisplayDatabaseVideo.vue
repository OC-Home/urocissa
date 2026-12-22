<script setup lang="ts">
import { GalleryVideo, IsolationId } from '@type/types'
import { useCurrentFrameStore } from '@/store/currentFrameStore'
import { onBeforeUnmount, ref, watch } from 'vue'

const props = defineProps<{
  isolationId: IsolationId
  hash: string
  database: GalleryVideo
  enableWatch: boolean
}>()

const currentFrameStore = useCurrentFrameStore(props.isolationId)

const videoRef = ref<HTMLVideoElement | null>(null)

if (props.enableWatch) {
  watch(videoRef, () => {
    currentFrameStore.video = videoRef.value
  })
}

onBeforeUnmount(() => {
  if (currentFrameStore.video === videoRef.value) {
    currentFrameStore.video = null
  }
})
</script>

<template>
  <video
    ref="videoRef"
    controls
    playsinline
    :autoplay="enableWatch"
    :src="`/get/video-preview/${hash}?updated_at=${database.updateAt}`"
    :style="{
      width: `${database.width}px`,
      height: `${database.height}px`,
      maxWidth: '100%',
      maxHeight: '100%'
    }"
  />
</template>
