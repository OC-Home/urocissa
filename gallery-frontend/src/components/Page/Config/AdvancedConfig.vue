<script setup lang="ts">
import { ref, watch } from 'vue'
import { useConfigStore } from '@/store/configStore'
import { useMessageStore } from '@/store/messageStore'
import type { AppConfig } from '@/api/config'
import type { WriteBehindConfig } from '@/api/config'
import WriteBehindSettings from './WriteBehindSettings.vue'

const authKey = defineModel<string | null>('authKey', { required: true })
const discordHookUrl = defineModel<string | null>('discordHookUrl', { required: true })
const readOnlyMode = defineModel<boolean>('readOnlyMode', { required: true })
const disableImg = defineModel<boolean>('disableImg', { required: true })
const hasDiscordHook = defineModel<boolean>('hasDiscordHook', { required: true })
const hasAuthKey = defineModel<boolean>('hasAuthKey', { required: true })
const writeBehind = defineModel<WriteBehindConfig>('writeBehind', { required: true })

const configStore = useConfigStore('mainId')
const messageStore = useMessageStore('mainId')
const loading = ref(false)

watch(hasDiscordHook, (newValue) => {
  if (!newValue) {
    discordHookUrl.value = ''
  }
})

watch(hasAuthKey, (newValue) => {
  if (!newValue) {
    authKey.value = ''
  }
})

const save = async () => {
  loading.value = true

  if (hasAuthKey.value && (authKey.value == null || authKey.value.trim() === '')) {
    messageStore.error('启用后请填写 JWT 认证密钥')
    loading.value = false
    return
  }

  if (
    hasDiscordHook.value &&
    (discordHookUrl.value == null || discordHookUrl.value.trim() === '')
  ) {
    messageStore.error('启用后请填写 Discord Webhook 地址')
    loading.value = false
    return
  }

  if (
    writeBehind.value.flushIntervalMs < 100 ||
    writeBehind.value.flushIntervalMs > 60_000 ||
    writeBehind.value.softLimitMiB <= 0 ||
    writeBehind.value.softLimitMiB >= writeBehind.value.hardLimitMiB ||
    writeBehind.value.hardLimitMiB > 256
  ) {
    messageStore.error('请检查延迟写入的时间间隔和内存限制')
    loading.value = false
    return
  }

  const payload: Partial<AppConfig> = {
    readOnlyMode: readOnlyMode.value,
    disableImg: disableImg.value,
    writeBehind: { ...writeBehind.value }
  }

  if (!hasAuthKey.value) {
    payload.authKey = ''
  } else if (authKey.value != null && authKey.value !== '') {
    payload.authKey = authKey.value
  }

  // Handle Discord Hook logic
  if (!hasDiscordHook.value) {
    payload.discordHookUrl = ''
  } else if (discordHookUrl.value != null && discordHookUrl.value !== '') {
    payload.discordHookUrl = discordHookUrl.value
  }

  const success = await configStore.updateConfig(payload)

  if (success === true) {
    messageStore.success('高级设置已保存')
  }
  loading.value = false
}
</script>

<template>
  <v-col cols="12">
    <v-card border rounded="lg" flat>
      <v-card-title class="font-weight-bold">高级设置</v-card-title>
      <v-divider class="mb-2" />

      <v-list-item
        title="只读模式"
        subtitle="禁止修改图库数据和服务器设置"
        @click="readOnlyMode = !readOnlyMode"
      >
        <template #append>
          <v-switch
            v-model="readOnlyMode"
            color="primary"
            hide-details
            inset
            @click.stop
          ></v-switch>
        </template>
      </v-list-item>

      <v-divider></v-divider>

      <v-list-item
        title="停用图片渲染"
        subtitle="仅用于调试，开启后将不显示图片"
        @click="disableImg = !disableImg"
      >
        <template #append>
          <v-switch v-model="disableImg" color="primary" inset hide-details @click.stop></v-switch>
        </template>
      </v-list-item>

      <v-divider></v-divider>

      <v-list-item
        title="Discord 通知"
        subtitle="将服务器错误发送到 Discord Webhook"
        @click="hasDiscordHook = !hasDiscordHook"
      >
        <template #append>
          <v-switch
            v-model="hasDiscordHook"
            color="primary"
            hide-details
            inset
            @click.stop
          ></v-switch>
        </template>
      </v-list-item>

      <v-list-item>
        <v-text-field
          v-model="discordHookUrl"
          :rules="[(v) => !hasDiscordHook || !!v || '必填']"
          label="Discord Webhook 地址"
          prepend-icon="mdi-webhook"
          placeholder="https://discord.com/api/..."
          variant="outlined"
          density="compact"
          :disabled="!hasDiscordHook"
          @click.stop
          class="py-2"
        ></v-text-field>
      </v-list-item>

      <v-divider></v-divider>

      <WriteBehindSettings v-model="writeBehind" />

      <v-divider></v-divider>
      <v-list-item
        title="JWT 认证密钥"
        subtitle="关闭后使用随机密钥"
        @click="hasAuthKey = !hasAuthKey"
      >
        <template #append>
          <v-switch v-model="hasAuthKey" color="primary" hide-details inset @click.stop></v-switch>
        </template>
      </v-list-item>
      <v-list-item>
        <v-text-field
          v-model="authKey"
          :rules="[(v) => !hasAuthKey || !!v || '必填']"
          label="JWT 认证密钥"
          prepend-icon="mdi-key-outline"
          placeholder="请输入 JWT 密钥"
          variant="outlined"
          density="compact"
          :disabled="!hasAuthKey"
          @click.stop
          class="py-2"
        >
        </v-text-field>
      </v-list-item>
      <v-card-actions class="justify-end px-4 pb-4">
        <v-btn color="primary" variant="flat" :loading="loading" @click="save" class="text-none">
          保存更改
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-col>
</template>
