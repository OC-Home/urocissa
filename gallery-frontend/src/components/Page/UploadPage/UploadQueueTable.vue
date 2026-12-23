<script setup lang="ts">
import { computed, shallowRef } from 'vue'
import { filesize } from 'filesize'
import type { UploadFileDescription } from '@/api/uploadTasks'
import { useUploadStore, type UploadTransfer } from '@/store/uploadStore'
import UploadStatus from './UploadStatus.vue'

const props = defineProps<{ taskId: string; files: readonly UploadFileDescription[] }>()
const store = useUploadStore('mainId')
const showAll = shallowRef(false)
const page = shallowRef(1)
const pageSize = 12
const pageCount = computed(() => Math.ceil(props.files.length / pageSize))
const active = computed(() => {
  const current = new Map<number, UploadTransfer>()
  for (const transfer of store.transfers.values()) {
    if (transfer.taskId === props.taskId && !transfer.controller.signal.aborted) current.set(transfer.index, transfer)
  }
  return current
})
const usingAll = computed(() => showAll.value || active.value.size === 0)
const visibleIndexes = computed(() => {
  if (!usingAll.value) return [...active.value.keys()]
  const start = (page.value - 1) * pageSize
  const end = Math.min(start + pageSize, props.files.length)
  return Array.from({ length: end - start }, (_, offset) => start + offset)
})
</script>

<template>
  <v-list-item v-if="active.size > 0">
    <v-btn
      variant="text"
      :text="usingAll ? '只看上传中' : '查看所有文件'"
      @click="showAll = !showAll"
    />
  </v-list-item>
  <template v-for="index in visibleIndexes" :key="index">
    <v-divider />
    <v-list-item v-if="files[index]" class="py-2">
      <v-list-item-title class="text-wrap text-break">{{ files[index].name }}</v-list-item-title>
      <v-list-item-subtitle class="text-wrap">
        {{ filesize(files[index].size) }}
      </v-list-item-subtitle>
      <UploadStatus :file="files[index]" :transfer="active.get(index)" />
    </v-list-item>
  </template>
  <v-list-item v-if="usingAll && pageCount > 1">
    <v-pagination
      v-model="page"
      :length="pageCount"
      :total-visible="3"
      density="compact"
      aria-label="上传文件分页"
    />
  </v-list-item>
</template>
