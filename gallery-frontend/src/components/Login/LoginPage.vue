<script setup lang="ts">
import axios from 'axios'
import { onMounted, ref } from 'vue'
import { useDisplay } from 'vuetify'
import { useRouter } from 'vue-router'
import { accountError, login, setupRequired } from '@/store/session'
import GalleryBrand from '@/components/Page/PageLayout/GalleryBrand.vue'
import { androidApkUrl, readAndroidReleases } from '@/api/androidReleases'
import PasswordField from '@/components/Account/PasswordField.vue'
import magpie from './magpie.png'

const router = useRouter()
const { mdAndUp } = useDisplay()
const username = ref('')
const password = ref('')
const error = ref('')
const loading = ref(false)
const apkAvailable = ref(false)

onMounted(async () => {
  try {
    apkAvailable.value = (await readAndroidReleases()).length > 0
  } catch {
    apkAvailable.value = false
  }
})

async function submit() {
  if (!username.value.trim() || !password.value || loading.value) return
  error.value = ''
  loading.value = true
  try {
    await login(username.value.trim(), password.value)
    await router.replace('/home')
  } catch (e) {
    error.value = axios.isAxiosError(e) && e.response?.status === 403
      ? '请使用 HTTPS 登录，或请管理员检查局域网 HTTP 和代理设置。'
      : accountError(e)
    password.value = ''
  } finally {
    loading.value = false
  }
}
</script>

<template>
  <v-row no-gutters class="h-100 overflow-y-auto">
    <v-col v-if="mdAndUp" cols="6" class="h-100">
      <v-img :src="magpie" alt="" height="100%" cover eager position="35% center" />
    </v-col>
    <v-col cols="12" md="6" class="d-flex align-center justify-center pa-6">
      <v-sheet max-width="390" class="w-100 py-6">
        <GalleryBrand class="justify-center mb-6" />
        <v-sheet tag="h1" class="text-headline-large font-weight-bold text-center mb-8">管理员登录</v-sheet>
        <v-alert v-if="setupRequired" type="info" variant="tonal" title="尚未初始化管理员">
          请在服务器终端创建首个管理员，然后刷新页面。
        </v-alert>
        <v-form v-else class="d-flex flex-column ga-5" @submit.prevent="submit">
          <v-text-field
            v-model="username"
            label="账号" autocomplete="username" variant="outlined" rounded="lg"
            prepend-inner-icon="mdi-account-outline" hide-details="auto" required
          />
          <PasswordField v-model="password" label="密码" current />
          <v-alert v-if="error" type="error" variant="tonal" density="compact">{{ error }}</v-alert>
          <v-btn
            type="submit" color="primary" rounded="lg" size="x-large" variant="flat"
            :disabled="!username.trim() || !password" :loading="loading" block
          >
            登录
          </v-btn>
          <v-sheet class="text-center text-medium-emphasis text-body-medium">
            <v-icon start icon="mdi-shield-check-outline" size="18" />
            登录后 7 天内有效
          </v-sheet>
        </v-form>
        <v-sheet class="d-flex flex-wrap justify-center ga-2 mt-5">
          <v-btn v-if="apkAvailable" :href="androidApkUrl('latest')" prepend-icon="mdi-download" variant="outlined" rounded="lg">
            下载 APK
          </v-btn>
          <v-btn to="/android" prepend-icon="mdi-android" variant="text" rounded="lg">
            {{ apkAvailable ? '版本详情' : 'Android 下载' }}
          </v-btn>
          <v-btn to="/certificates" prepend-icon="mdi-certificate-outline" variant="text" rounded="lg">
            HTTPS 证书
          </v-btn>
        </v-sheet>
      </v-sheet>
    </v-col>
  </v-row>
</template>
