<script setup lang="ts">
import { computed, shallowRef, watch } from 'vue'
import { fetchMediaLocation, type MediaLocation } from '@/api/location'

const props = defineProps<{ hash: string }>()
const location = shallowRef<MediaLocation | null>(null)
const area = computed(() => location.value?.areas.at(-1))
const name = computed(() => [...new Set(location.value?.areas.map(item => item.name))].join(' · '))

watch(() => props.hash, (hash, _previous, onCleanup) => {
  const request = new AbortController()
  onCleanup(() => { request.abort() })
  location.value = null
  void fetchMediaLocation(hash, request.signal).then((next) => {
    if (!request.signal.aborted) location.value = next
  }).catch(() => undefined)
}, { immediate: true })
</script>

<template>
  <v-list-item
    v-if="area"
    prepend-icon="mdi-map-marker-outline"
    append-icon="mdi-map-outline"
    title="拍摄地点"
    :to="{ name: 'locationMap', query: { area: area.id } }"
  >
    <v-list-item-subtitle class="text-wrap">{{ name }}</v-list-item-subtitle>
    <v-list-item-subtitle v-if="location?.cluster && location.cluster !== name" class="text-wrap">
      地点聚类 {{ location.cluster }}
    </v-list-item-subtitle>
  </v-list-item>
</template>
