<template>
  <v-list-item
    exact
    prepend-icon="mdi-calendar-search-outline"
    :to="`/all?locate=${props.hash}`"
  >
    <v-list-item-title class="wrap">{{ '在时间线中查看' }}</v-list-item-title>
  </v-list-item>
</template>
<script setup lang="ts">
const props = defineProps<{
  hash: string
}>()
</script>
