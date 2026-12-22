<script setup lang="ts">
import { ref } from 'vue'
import ServerFilePicker from './ServerFilePicker.vue'
import { useConfigStore } from '@/store/configStore'
import { useMessageStore } from '@/store/messageStore'

const syncPaths = defineModel<string[]>('syncPaths', { required: true })
const configStore = useConfigStore('mainId')
const messageStore = useMessageStore('mainId')

const showFilePicker = ref(false)
const loading = ref(false)

const removePath = (path: string) => {
  syncPaths.value = syncPaths.value.filter((p) => p !== path)
}

const onFilePickerSelect = (path: string) => {
  if (path && !syncPaths.value.includes(path)) {
    syncPaths.value = [...syncPaths.value, path]
  }
}

const save = async () => {
  loading.value = true
  const success = await configStore.updateConfig({
    syncPaths: syncPaths.value
  })

  if (success === true) {
    messageStore.success('监控目录已保存')
  }
  loading.value = false
}
</script>

<template>
  <v-col cols="12">
    <v-card border rounded="lg" flat>
      <v-card-title class="font-weight-bold">存储与同步</v-card-title>
      <v-divider class="mb-2" />

      <v-list-item
        title="监控目录"
        subtitle="自动扫描发生变化的文件"
        prepend-icon="mdi-folder-network-outline"
        lines="two"
      >
        <template #append>
          <v-btn
            variant="tonal"
            prepend-icon="mdi-plus"
            class="text-none font-weight-medium"
            @click="showFilePicker = true"
          >
            添加目录
          </v-btn>
        </template>
      </v-list-item>

      <v-divider></v-divider>
      <v-list v-if="syncPaths.length > 0" lines="one">
        <template v-for="(path, index) in syncPaths" :key="path">
          <v-list-item :title="path">
            <template #append>
              <v-btn
                icon="mdi-delete-outline"
                variant="text"
                density="comfortable"
                @click="removePath(path)"
                aria-label="移除目录"
                color="error"
              ></v-btn>
            </template>
          </v-list-item>
          <v-divider v-if="index !== syncPaths.length - 1"></v-divider>
        </template>
      </v-list>

      <v-empty-state
        v-else
        icon="mdi-folder-open-outline"
        title="还没有监控目录"
        text="添加目录后，系统将自动监控文件变化。"
      ></v-empty-state>

      <v-card-actions class="justify-end px-4 pb-4">
        <v-btn color="primary" variant="flat" :loading="loading" @click="save" class="text-none">
          保存更改
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-col>
  <ServerFilePicker v-model="showFilePicker" @select="onFilePickerSelect" />
</template>
