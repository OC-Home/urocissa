<template>
  <v-dialog v-model="modalStore.showShareLoginModal" persistent max-width="400">
    <v-card variant="elevated" retain-focus rounded="xl">
      <template #title>
        {{ shareStore.isLinkExpired ? '链接已过期' : '需要密码' }}
      </template>

      <template #text>
        <div v-if="shareStore.isLinkExpired">
          此分享链接已过期，无法访问。
        </div>

        <div v-else>
          <div>此分享链接受密码保护，请输入密码后继续。</div>
          <v-text-field
            v-model="password"
            label="密码"
            type="password"
            variant="outlined"
            :error-messages="errorMessage"
            @keyup.enter="submit"
            autofocus
            :loading="loading"
            :disabled="loading"
            class="mt-3"
          ></v-text-field>
        </div>
      </template>

      <template v-if="!shareStore.isLinkExpired">
        <v-divider />

        <v-card-actions>
          <v-spacer />
          <v-btn color="primary" variant="elevated" @click="submit" :loading="loading">
            解锁
          </v-btn>
        </v-card-actions>
      </template>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import { ref, watch } from 'vue'
import { useModalStore } from '@/store/modalStore'
import { useMessageStore } from '@/store/messageStore'
import { useShareStore } from '@/store/shareStore'
import axios from 'axios'

const modalStore = useModalStore('mainId')

const messageStore = useMessageStore('mainId')
const shareStore = useShareStore('mainId')

const password = ref('')

const errorMessage = ref('')
const loading = ref(false)

watch(
  () => modalStore.showShareLoginModal,
  (val) => {
    if (val) {
      errorMessage.value = ''
      password.value = ''
      loading.value = false
    }
  }
)

const submit = async () => {
  if (!password.value) return

  loading.value = true
  errorMessage.value = ''

  try {
    await axios.post(
      '/get/prefetch',
      {},
      {
        params: {
          locate: shareStore.albumId
        },
        headers: {
          'x-album-id': shareStore.albumId,
          'x-share-id': shareStore.shareId,
          'x-share-password': password.value
        }
      }
    )

    shareStore.password = password.value
    errorMessage.value = ''
    password.value = ''
    modalStore.showShareLoginModal = false
  } catch (error: unknown) {
    if (axios.isAxiosError(error)) {
      const status = error.response?.status

      if (status === 403) {
        shareStore.isLinkExpired = true
        messageStore.error('分享链接已过期。')
      } else if (status === 401) {
        errorMessage.value = '密码错误'
      } else {
        errorMessage.value = '服务器出错或请求无效。'
      }
    } else {
      errorMessage.value = '发生意外错误，请重试。'
    }
  } finally {
    loading.value = false
  }
}
</script>
