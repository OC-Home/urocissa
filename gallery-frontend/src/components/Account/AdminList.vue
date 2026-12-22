<script setup lang="ts">
import { ref, watch } from 'vue'
import { useDisplay } from 'vuetify'
import { watchDebounced } from '@vueuse/core'
import { accountApi, session, type Profile } from '@/store/session'
import { useMessageStore } from '@/store/messageStore'
import AccountDialog from './AccountDialog.vue'

const { smAndDown } = useDisplay()
const rows = ref<Profile[]>([])
const search = ref('')
const page = ref(1)
const total = ref(0)
const busy = ref(false)
const failed = ref(false)
const messages = useMessageStore('mainId')
const edit = ref<{ action: 'create' | 'reset' | 'status'; target?: Profile } | null>(null)
let request = 0
async function load() {
  const id = ++request
  failed.value = false
  busy.value = true
  try {
    const { data } = await accountApi.get<{ items: Profile[]; total: number }>('/get/admins', {
      params: { q: search.value.trim(), page: page.value }
    })
    if (id !== request) return
    rows.value = data.items
    total.value = data.total
  } catch {
    if (id === request) failed.value = true
  } finally {
    if (id === request) busy.value = false
  }
}
watchDebounced(search, () => {
  if (page.value !== 1) page.value = 1
  else void load()
}, { debounce: 250 })
watch(page, load, { immediate: true })

function saved(updated: Profile) {
  const item = rows.value.find(row => row.id === updated.id)
  if (item) Object.assign(item, updated)
  else void load()
  messages.success(edit.value?.action === 'reset' ? '密码已重置，该账号已退出所有设备' : '账号已保存')
  edit.value = null
}

function lastLogin(row: Profile) {
  return row.lastLogin === null ? '从未登录' : new Date(row.lastLogin * 1000).toLocaleString('zh-CN')
}
</script>

<template>
  <v-sheet class="d-flex align-center ga-3 mb-4">
    <v-text-field
      v-model="search" label="搜索账号" prepend-inner-icon="mdi-magnify"
      density="compact" hide-details variant="outlined" rounded="lg" max-width="380"
    />
    <v-spacer v-if="!smAndDown" />
    <v-btn prepend-icon="mdi-plus" color="primary" rounded="lg" variant="flat" @click="edit = { action: 'create' }">
      新建账号
    </v-btn>
  </v-sheet>
  <v-progress-linear v-if="busy" indeterminate color="primary" aria-label="加载账号" />
  <v-alert v-if="failed" type="error" variant="tonal" title="账号加载失败">
    <template #append><v-btn variant="text" @click="load">重试</v-btn></template>
  </v-alert>
  <v-empty-state v-else-if="!busy && !rows.length" icon="mdi-account-search-outline" title="没有匹配的账号" />
  <v-table v-else-if="rows.length" hover class="border rounded-lg">
    <thead>
      <tr>
        <th scope="col">账号</th>
        <th scope="col">状态</th>
        <th v-if="!smAndDown" scope="col">上次登录</th>
        <th scope="col" class="text-end">操作</th>
      </tr>
    </thead>
    <tbody>
      <tr v-for="row in rows" :key="row.id">
        <td :class="{ 'pe-0': smAndDown }">
          <v-list-item
            class="px-0 py-3" :max-width="smAndDown ? 145 : 320"
            :title="row.displayName" :subtitle="'@' + row.username"
          >
            <template v-if="!smAndDown" #prepend>
              <v-avatar color="primary" variant="tonal">{{ Array.from(row.displayName)[0] }}</v-avatar>
            </template>
            <template v-if="row.id === session?.user.id" #append>
              <v-chip size="x-small" class="ms-1">我</v-chip>
            </template>
          </v-list-item>
          <v-sheet v-if="smAndDown" color="transparent" class="text-caption text-medium-emphasis pb-2">
            {{ lastLogin(row) }}
          </v-sheet>
        </td>
        <td>
          <v-chip :color="row.enabled ? 'success' : 'secondary'" size="small">
            {{ row.enabled ? '正常' : '已停用' }}
          </v-chip>
        </td>
        <td v-if="!smAndDown">{{ lastLogin(row) }}</td>
        <td class="text-end text-no-wrap">
          <v-btn v-if="row.id === session?.user.id" to="/account" color="primary" variant="text" slim>
            {{ smAndDown ? '我的' : '我的账号' }}
          </v-btn>
          <template v-else>
            <v-btn v-if="!smAndDown" color="primary" variant="text" prepend-icon="mdi-key-outline" @click="edit = { action: 'reset', target: row }">
              重置密码
            </v-btn>
            <v-menu location="bottom end">
              <template #activator="{ props }">
                <v-btn v-bind="props" :aria-label="'管理账号 ' + row.username" icon="mdi-dots-horizontal" variant="text" />
              </template>
              <v-list slim rounded="lg">
                <v-list-item v-if="smAndDown" title="重置密码" prepend-icon="mdi-key-outline" @click="edit = { action: 'reset', target: row }" />
                <v-list-item
                  :title="row.enabled ? '停用账号' : '启用账号'"
                  :class="{ 'text-error': row.enabled }"
                  :prepend-icon="row.enabled ? 'mdi-account-cancel-outline' : 'mdi-account-check-outline'"
                  @click="edit = { action: 'status', target: row }"
                />
              </v-list>
            </v-menu>
          </template>
        </td>
      </tr>
    </tbody>
  </v-table>
  <v-pagination v-if="total > 20" v-model="page" :length="Math.ceil(total / 20)" class="mt-3" />
  <AccountDialog v-if="edit" :action="edit.action" :target="edit.target" @close="edit = null" @saved="saved" />
</template>
