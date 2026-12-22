<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useDisplay } from 'vuetify'
import { useClipboard } from '@vueuse/core'
import BaseModal from '@/components/Modal/BaseModal.vue'
import ShareSettingsForm from '@/components/Modal/ShareSettingsForm.vue'
import { ShareFormData } from '@type/types'
import { useMessageStore } from '@/store/messageStore'


const props = withDefaults(
  defineProps<{
    title: string
    shareLink?: string | null
    loading?: boolean
    mode: 'create' | 'edit'
  }>(),
  {
    shareLink: null,
    loading: false
  }
)

const emit = defineEmits<{
  create: [formData: ShareFormData]
  update: [formData: ShareFormData]
  copy: [link: string]
}>()

const modelValue = defineModel<boolean>({ required: true })
const formState = defineModel<ShareFormData>('formState', { required: true })

const { mobile } = useDisplay()
const { copy, copied } = useClipboard({ legacy: true })
const messageStore = useMessageStore('mainId')

const lastSavedState = ref('')

  watch(
  () => props.shareLink,
  (newLink) => {
    // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
    if (newLink !== null && newLink !== undefined && newLink !== '') {
      lastSavedState.value = JSON.stringify(formState.value)
    }
  }
)

// eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
const showLinkDisplay = computed(() => props.shareLink !== null && props.shareLink !== undefined && props.shareLink !== '')

const isFormValid = computed(() => {
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
  if (formState.value.passwordRequired && (formState.value.password === null || formState.value.password === undefined || formState.value.password === '')) return false
  return true
})

const hasChanges = computed(() => {
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
  if (props.shareLink === null || props.shareLink === undefined || props.shareLink === '') return true
  return JSON.stringify(formState.value) !== lastSavedState.value
})

const buttonLabel = computed(() => {
  if (props.mode === 'edit') {
    return '保存更改'
  }
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
  if (props.shareLink === null || props.shareLink === undefined || props.shareLink === '') return '创建链接'
  if (hasChanges.value) return '保存更改'
  return copied.value ? '已复制' : '复制链接'
})

const handleAction = async () => {
  if (props.mode === 'edit') {
    emit('update', { ...formState.value })
    return
  }

  // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
  if (props.shareLink === null || props.shareLink === undefined || props.shareLink === '') {
    emit('create', { ...formState.value })
  } else if (hasChanges.value) {
    emit('update', { ...formState.value })
    lastSavedState.value = JSON.stringify(formState.value)
  } else {
    // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
    if (props.shareLink !== null && props.shareLink !== undefined && props.shareLink !== '') {
      await copy(props.shareLink)
      messageStore.success('分享链接已复制')
      emit('copy', props.shareLink)
    }
  }
}

defineExpose({
  markAsSaved: () => {
    lastSavedState.value = JSON.stringify(formState.value)
  }
})
</script>

<template>
  <BaseModal
    v-model="modelValue"
    :title="title"
    :width="mobile ? '100%' : 450"
    :fullscreen="mobile"
  >
    <ShareSettingsForm v-model="formState" />

    <template #actions>
      <v-sheet
        :border="showLinkDisplay"
        :color="showLinkDisplay ? 'surface-light' : 'transparent'"
        :class="[
          'd-flex w-100',
          mobile ? 'flex-column pa-2' : 'align-center pr-1',
          showLinkDisplay && !mobile ? 'pl-4' : '',
          !showLinkDisplay && !mobile ? 'justify-end pa-2' : ''
        ]"
        :height="mobile ? 'auto' : 54"
      >
        <v-sheet
          color="transparent"
          v-if="showLinkDisplay && !mobile"
          class="text-body-medium text-medium-emphasis text-truncate flex-grow-1 mr-3"
          style="user-select: all"
        >
          {{ shareLink }}
        </v-sheet>

        <v-sheet
          v-if="showLinkDisplay && mobile"
          color="surface-light"
          class="pa-3 mb-2 rounded text-body-medium text-medium-emphasis"
          style="user-select: all; word-break: break-all"
        >
          {{ shareLink }}
        </v-sheet>

        <v-btn
          color="primary"
          variant="flat"
          :width="mobile ? '100%' : 150"
          height="44"
          class="text-capitalize"
          :loading="loading"
          :disabled="!isFormValid"
          @click="handleAction"
        >
          {{ buttonLabel }}
        </v-btn>
      </v-sheet>
    </template>
  </BaseModal>
</template>
