<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { session } from '@/store/session'
import GalleryBrand from './PageLayout/GalleryBrand.vue'

const certificateUrl = '/certificates/urocissa-trust.crt'
const state = ref<'loading' | 'ready' | 'unavailable' | 'error'>('loading')

async function checkCertificate() {
  state.value = 'loading'
  try {
    const response = await fetch(certificateUrl, { method: 'HEAD', cache: 'no-store' })
    state.value = response.ok && response.headers.get('content-type') === 'application/x-pem-file'
      ? 'ready'
      : response.status >= 500 ? 'error' : 'unavailable'
  } catch {
    state.value = 'error'
  }
}

onMounted(checkCertificate)
</script>

<template>
  <v-container max-width="880" class="px-4 px-sm-6 py-6 py-sm-12">
    <v-sheet color="transparent" class="d-flex flex-wrap align-center justify-space-between ga-2 mb-6">
      <GalleryBrand />
      <v-btn :to="session ? '/home' : '/login'" variant="text">
        {{ session ? '进入图库' : '管理员登录' }}
      </v-btn>
    </v-sheet>

    <v-sheet color="transparent" class="d-flex flex-wrap align-center justify-space-between ga-2 mb-4">
      <v-sheet tag="h1" color="transparent" class="text-headline-medium">HTTPS 证书</v-sheet>
      <v-btn to="/android" prepend-icon="mdi-android" variant="text">Android 下载</v-btn>
    </v-sheet>
    <v-progress-linear v-if="state === 'loading'" indeterminate color="primary" aria-label="检查证书" />
    <v-alert v-else-if="state === 'error'" type="error" variant="tonal" title="暂时无法检查证书">
      <template #append>
        <v-btn variant="text" @click="checkCertificate">重试</v-btn>
      </template>
    </v-alert>
    <v-alert v-else-if="state === 'unavailable'" type="info" variant="tonal" title="暂无可下载的信任证书">
      使用系统已信任的 HTTPS 证书时可直接连接。若使用私有签发机构，请向管理员获取信任证书。
    </v-alert>
    <v-card v-else variant="flat" border rounded="lg">
      <v-card-item prepend-icon="mdi-certificate-outline" title="服务器信任证书" subtitle="urocissa-trust.crt · PEM" />
      <v-card-text>
        确认文件来自你的服务器管理员后，在 Android App 打开「服务器连接」，开启 HTTPS，选择「导入服务器证书」，然后测试连接。
      </v-card-text>
      <v-card-actions class="px-4 pb-4">
        <v-btn :href="certificateUrl" download prepend-icon="mdi-download" color="primary" variant="flat" rounded="lg">
          下载证书
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-container>
</template>
