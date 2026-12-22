<template>
  <v-list-item prepend-icon="mdi-star" @click="setFavorite(props.indexList, true, isolationId)">
    <v-list-item-title class="wrap">收藏</v-list-item-title>
  </v-list-item>
</template>

<script lang="ts" setup>
import { useRoute } from 'vue-router'
import { getIsolationIdByRoute } from '@utils/getter'
import { setFavorite } from '@/api/editFlags'
import type { SelectionInput } from '@/type/selection'

const props = defineProps<{
  indexList: SelectionInput
}>()

const route = useRoute()
const isolationId = getIsolationIdByRoute(route)
</script>
