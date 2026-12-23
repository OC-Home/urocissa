<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from 'vue'
import { latLngBounds, map, polygon, circleMarker, featureGroup, tileLayer, type Map, type FeatureGroup } from 'leaflet'
import { useTheme } from 'vuetify'
import 'leaflet/dist/leaflet.css'
import type { MapArea } from '@/api/location'

const props = defineProps<{ areas: MapArea[]; selected?: string }>()
const emit = defineEmits<{ select: [areaId: string] }>()
const host = useTemplateRef<{ $el: HTMLElement }>('mapHost')
const theme = useTheme()
const basemapFailed = shallowRef(false)
let leaflet: Map | undefined
let layer: FeatureGroup | undefined
let resizeObserver: ResizeObserver | undefined

function draw(fit: boolean) {
  const element = host.value?.$el
  if (!leaflet || !layer || !element) return
  layer.clearLayers()
  const styles = getComputedStyle(element)
  const primary = `rgb(${styles.getPropertyValue('--v-theme-primary')})`
  const bounds = latLngBounds([])
  for (const area of props.areas) {
    const selected = area.id === props.selected
    const style = { color: primary, fillOpacity: selected ? 0.28 : 0.14, weight: selected ? 3 : 1.5 }
    const outline = area.rings.length
      ? polygon(area.rings.map(ring => ring.map(([longitude, latitude]): [number, number] => [latitude, longitude])), style)
      : circleMarker([area.center.latitude, area.center.longitude], { ...style, radius: 8, fillOpacity: 0.65 })
    const tooltip = document.createElement('span')
    tooltip.textContent = `${area.name} · ${area.count} 项`
    outline.bindTooltip(tooltip, { direction: 'auto' })
    outline.on('click', () => { emit('select', area.id) })
    layer.addLayer(outline)
    if ('getBounds' in outline) bounds.extend(outline.getBounds())
    else bounds.extend(outline.getLatLng())
  }
  if (fit && bounds.isValid()) {
    leaflet.stop()
    leaflet.invalidateSize({ pan: false })
    leaflet.fitBounds(bounds, { padding: [24, 24], maxZoom: 12, animate: false })
  }
}

onMounted(() => {
  const element = host.value?.$el
  if (!element) return
  leaflet = map(element, {
    center: [34, 106],
    zoom: 4,
    minZoom: 2,
    maxZoom: 17,
    zoomControl: false,
    attributionControl: false,
    scrollWheelZoom: false
  })
  tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
    referrerPolicy: 'strict-origin'
  })
    .on('loading', () => { basemapFailed.value = false })
    .on('tileerror', () => { basemapFailed.value = true })
    .addTo(leaflet)
  layer = featureGroup().addTo(leaflet)
  resizeObserver = new ResizeObserver(() => leaflet?.invalidateSize())
  resizeObserver.observe(element)
  draw(true)
})

watch(() => props.areas, () => { draw(true) })
watch(() => theme.current.value.dark, () => { draw(false) }, { flush: 'post' })
onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  leaflet?.remove()
})
</script>

<template>
  <v-card flat border rounded="lg">
    <v-sheet
      ref="mapHost"
      height="clamp(330px, 55dvh, 650px)"
      min-width="0"
      class="location-map w-100"
      role="region"
      aria-label="拍摄地点地图"
    />
    <v-card-actions>
      <v-btn icon="mdi-plus" aria-label="放大地图" variant="text" @click="leaflet?.zoomIn()" />
      <v-btn icon="mdi-minus" aria-label="缩小地图" variant="text" @click="leaflet?.zoomOut()" />
      <v-btn icon="mdi-fit-to-screen-outline" aria-label="适应地图范围" variant="text" @click="draw(true)" />
      <v-spacer />
      <v-btn
        href="https://www.openstreetmap.org/copyright"
        target="_blank"
        rel="noopener noreferrer"
        variant="text"
        size="small"
        text="© OpenStreetMap 贡献者"
      />
    </v-card-actions>
    <v-alert
      v-if="basemapFailed"
      type="warning"
      variant="tonal"
      density="compact"
      class="ma-2"
      text="部分底图加载失败，仍可查看拍摄地点。"
    />
  </v-card>
</template>

<style scoped>
.location-map {
  isolation: isolate;
  background: rgb(var(--v-theme-surface-light));
}

.location-map :deep(.leaflet-tooltip) {
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-on-surface));
  border-color: transparent;
}
</style>
