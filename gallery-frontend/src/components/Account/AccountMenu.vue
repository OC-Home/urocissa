<script setup lang="ts">
import { session, logout } from '@/store/session'
</script>

<template>
  <v-menu v-if="session" location="bottom end" :offset="6">
    <template #activator="{ props }">
      <v-btn v-bind="props" icon aria-label="账号菜单" class="ms-2">
        <v-avatar color="primary" variant="tonal" size="36" class="font-weight-bold">
          {{ Array.from(session.user.displayName)[0] }}
        </v-avatar>
      </v-btn>
    </template>
    <v-list rounded="lg" slim min-width="210" max-width="300">
      <v-list-item :title="session.user.displayName" :subtitle="'@' + session.user.username" />
      <v-divider class="my-1" />
      <v-list-item title="我的账号" prepend-icon="mdi-account-outline" to="/account" />
      <v-list-item title="管理员列表" prepend-icon="mdi-account-group-outline" to="/account/admins" />
      <v-list-item title="Android 版本管理" prepend-icon="mdi-package-variant-closed" to="/account/android-releases" />
      <v-list-item title="Android 下载" prepend-icon="mdi-android" to="/android" />
      <v-divider class="my-1" />
      <v-list-item title="退出登录" prepend-icon="mdi-logout" class="text-error" @click="logout" />
    </v-list>
  </v-menu>
</template>
