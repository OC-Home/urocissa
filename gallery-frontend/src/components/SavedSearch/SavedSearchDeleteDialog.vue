<script setup lang="ts">
import BaseModal from '@/components/Modal/BaseModal.vue'
import type { SavedSearch } from '@/type/types'

withDefaults(
  defineProps<{
    search: SavedSearch | null
    loading?: boolean
  }>(),
  {
    loading: false
  }
)

const isOpen = defineModel<boolean>({ required: true })
const emit = defineEmits<{
  confirm: []
}>()
</script>

<template>
  <BaseModal v-model="isOpen" title="删除已保存的搜索" :loading="loading" :width="400">
    <v-alert
      icon="mdi-delete-outline"
      color="warning"
      variant="tonal"
      :title="search?.name ?? ''"
      text="这条搜索将从侧边栏中移除。"
    />

    <template #actions>
      <v-spacer />
      <v-btn variant="text" :disabled="loading" @click="isOpen = false">取消</v-btn>
      <v-btn
        prepend-icon="mdi-delete-outline"
        color="error"
        variant="flat"
        :loading="loading"
        @click="emit('confirm')"
      >
        删除
      </v-btn>
    </template>
  </BaseModal>
</template>
