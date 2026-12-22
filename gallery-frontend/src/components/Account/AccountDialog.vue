<script setup lang="ts">
import { computed, ref } from 'vue'
import { accountApi, accountError, endSession, type Profile } from '@/store/session'
import BaseModal from '@/components/Modal/BaseModal.vue'
import PasswordField from './PasswordField.vue'

const props = defineProps<{
  action: 'create' | 'profile' | 'password' | 'reset' | 'status'
  target?: Profile
}>()
const emit = defineEmits<{ close: []; saved: [profile: Profile] }>()
const username = ref('')
const name = ref(props.target?.displayName ?? '')
const current = ref('')
const password = ref('')
const confirm = ref('')
const loading = ref(false)
const error = ref('')
const statusLabel = computed(() => props.target?.enabled === true ? '停用账号' : '启用账号')
const title = computed(() => ({
  create: '新建账号', profile: '编辑个人资料', password: '修改密码',
  reset: '重置密码', status: statusLabel.value
})[props.action])
const passwordRequired = computed(() => ['create', 'password', 'reset'].includes(props.action))

async function submit() {
  if (loading.value) return
  if (props.action === 'create' && !/^[a-zA-Z0-9._-]{1,48}$/.test(username.value.trim())) {
    error.value = '账号限 1 至 48 位，可使用英文字母、数字、点、下划线和短横线'
    return
  }
  if ((props.action === 'profile' || props.action === 'create') && !name.value.trim()) {
    error.value = '请输入显示名'
    return
  }
  if (props.action !== 'profile' && !current.value) {
    error.value = '请输入你本人的当前密码'
    return
  }
  if (passwordRequired.value) {
    if (Array.from(password.value.trim()).length < 12) {
      error.value = '新密码至少需要 12 个字符'
      return
    }
    if (password.value !== confirm.value) {
      error.value = '两次输入的新密码不一致'
      return
    }
  }
  error.value = ''
  loading.value = true
  try {
    const proof = { currentPassword: current.value }
    const change = { ...proof, password: password.value }
    const displayName = name.value.trim()
    let updated: Profile
    if (props.action === 'profile') {
      updated = (await accountApi.put<Profile>('/put/account/profile', { displayName })).data
    } else if (props.action === 'create') {
      updated = (await accountApi.post<Profile>('/post/admins', { ...change, username: username.value.trim(), displayName })).data
    } else if (props.action === 'password') {
      await accountApi.put('/put/account/password', change)
      endSession()
      return
    } else {
      if (!props.target) return
      const url = '/put/admins/' + props.target.id
      updated = props.action === 'reset'
        ? (await accountApi.put<Profile>(url + '/password', change)).data
        : (await accountApi.put<Profile>(url + '/status', { ...proof, enabled: !props.target.enabled })).data
    }
    emit('saved', updated)
  } catch (e) {
    error.value = accountError(e)
    current.value = ''
  } finally {
    loading.value = false
  }
}
</script>

<template>
  <BaseModal
    :model-value="true" :title="title" :loading="loading" :width="460"
    @update:model-value="emit('close')"
  >
    <v-form id="account-form" class="d-flex flex-column ga-4" @submit.prevent="submit">
      <v-list-item v-if="target" class="px-0" :title="target.displayName" :subtitle="'@' + target.username">
        <template #prepend>
          <v-avatar color="primary" variant="tonal">{{ Array.from(target.displayName)[0] }}</v-avatar>
        </template>
      </v-list-item>
      <v-alert v-if="action === 'reset'" type="warning" variant="tonal" density="compact">
        重置后，该账号将退出所有设备。
      </v-alert>
      <v-alert v-if="action === 'password'" type="info" variant="tonal" density="compact">
        修改后，你需要在所有设备上重新登录。
      </v-alert>
      <v-alert v-if="action === 'status' && target?.enabled" type="error" variant="tonal" density="compact">
        停用后，该账号将退出所有设备，且无法登录。图库内容将保留。
      </v-alert>
      <v-alert v-if="action === 'create'" type="info" variant="tonal" density="compact">
        新管理员拥有全部管理权限，可以访问整个图库。
      </v-alert>
      <v-text-field
        v-if="action === 'create'" v-model="username" autocomplete="off"
        label="登录账号" maxlength="48" variant="outlined" hide-details="auto" required
      />
      <v-text-field
        v-if="action === 'profile' || action === 'create'" v-model="name"
        label="显示名" maxlength="48" variant="outlined" hide-details="auto" required
      />
      <PasswordField v-if="action !== 'profile'" v-model="current" label="我的当前密码" current />
      <template v-if="passwordRequired">
        <PasswordField v-model="password" label="新密码（至少 12 个字符）" />
        <PasswordField v-model="confirm" label="确认新密码" />
      </template>
      <v-alert v-if="error" type="error" variant="tonal" density="compact">{{ error }}</v-alert>
    </v-form>
    <template #actions>
      <v-btn :disabled="loading" @click="emit('close')">取消</v-btn>
      <v-btn
        form="account-form" type="submit" :loading="loading" variant="flat" rounded="lg"
        :color="action === 'status' && target?.enabled ? 'error' : 'primary'"
      >
        {{ action === 'status' ? statusLabel : action === 'reset' ? '确认重置' : '保存' }}
      </v-btn>
    </template>
  </BaseModal>
</template>
