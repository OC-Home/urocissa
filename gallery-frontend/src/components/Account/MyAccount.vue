<script setup lang="ts">
import { ref } from 'vue'
import { session, logout, type Profile } from '@/store/session'
import { useMessageStore } from '@/store/messageStore'
import AccountDialog from './AccountDialog.vue'

const edit = ref<'profile' | 'password' | null>(null)
const messages = useMessageStore('mainId')
function saved(user: Profile) {
  if (session.value) session.value.user.displayName = user.displayName
  edit.value = null
  messages.success('个人资料已保存')
}
</script>

<template>
  <v-row v-if="session" density="comfortable">
    <v-col cols="12" lg="5">
      <v-list border rounded="lg" class="py-3">
        <v-list-item :title="session.user.displayName" :subtitle="'@' + session.user.username">
          <template #prepend>
            <v-avatar color="primary" variant="tonal" size="64" class="text-headline-medium">
              {{ Array.from(session.user.displayName)[0] }}
            </v-avatar>
          </template>
          <template #append>
            <v-btn aria-label="编辑个人资料" variant="text" icon="mdi-pencil-outline" @click="edit = 'profile'" />
          </template>
        </v-list-item>
      </v-list>
    </v-col>
    <v-col cols="12" lg="7">
      <v-list border rounded="lg">
        <v-list-item prepend-icon="mdi-lock-outline" title="修改密码" append-icon="mdi-chevron-right" @click="edit = 'password'" />
        <v-divider class="my-1" />
        <v-list-item prepend-icon="mdi-clock-outline" title="登录有效期" :subtitle="'7 天 · ' + new Date(session.expiresAt * 1000).toLocaleString('zh-CN') + ' 到期'" />
        <v-list-item prepend-icon="mdi-history" title="上次登录" :subtitle="session.user.lastLogin === null ? '首次登录' : new Date(session.user.lastLogin * 1000).toLocaleString('zh-CN')" />
      </v-list>
      <v-btn block class="mt-6" prepend-icon="mdi-logout" color="error" size="large" variant="outlined" rounded="lg" @click="logout">
        退出登录
      </v-btn>
    </v-col>
    <AccountDialog v-if="edit" :action="edit" :target="session.user" @close="edit = null" @saved="saved" />
  </v-row>
</template>
