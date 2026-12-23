<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useInitializedStore } from '@/store/initializedStore'
import PageTemplate from '@/components/Page/PageLayout/PageTemplate.vue'
import AdminList from './AdminList.vue'
import MediaDeletions from './MediaDeletions.vue'
import MyAccount from './MyAccount.vue'

const route = useRoute()
const router = useRouter()
const admins = computed(() => route.params.section === 'admins')
const deletions = computed(() => !admins.value && route.query.tab === 'media-deletions')
const initialized = useInitializedStore('mainId')
onMounted(() => { initialized.initialized = true })
onBeforeUnmount(() => { initialized.initialized = false })
</script>

<template>
  <PageTemplate preset="card" width="full">
    <template #content>
      <v-tabs :model-value="admins ? 'admins' : deletions ? 'deletions' : 'me'" color="primary" class="border-b mb-5">
        <v-tab value="me" @click="router.replace('/account')">我的账号</v-tab>
        <v-tab value="admins" @click="router.replace('/account/admins')">管理员列表</v-tab>
        <v-tab value="deletions" @click="router.replace('/account?tab=media-deletions')">素材删除记录</v-tab>
      </v-tabs>
      <AdminList v-if="admins" />
      <MediaDeletions v-else-if="deletions" />
      <MyAccount v-else />
    </template>
  </PageTemplate>
</template>
