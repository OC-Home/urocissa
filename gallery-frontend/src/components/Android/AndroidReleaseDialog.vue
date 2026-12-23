<script setup lang="ts">
import { computed, onBeforeUnmount, ref, shallowRef } from 'vue'
import {
  androidApkLimit,
  androidReleaseError,
  deleteAndroidRelease,
  updateAndroidRelease,
  uploadAndroidRelease,
  type AndroidRelease
} from '@/api/androidReleases'

const props = defineProps<{
  mode: 'upload' | 'edit' | 'delete'
  release?: AndroidRelease
}>()
const emit = defineEmits<{
  close: []
  saved: [release: AndroidRelease]
  deleted: [code: number]
}>()

const versionCode = ref('')
const versionName = ref('')
const file = shallowRef<File | null>(null)
const notes = ref(props.release?.notes ?? '')
const published = ref(props.release?.publishedAt != null)
const busy = ref(false)
const error = ref('')
const progress = ref(0)
let controller: AbortController | undefined

const title = computed(() => {
  if (props.mode === 'upload') return '上传 APK'
  if (props.mode === 'delete') return '删除 APK 版本'
  return '编辑 APK 版本'
})
const releaseCode = computed(() => {
  const code = versionCode.value.trim()
  const parsed = Number(code)
  return /^\d+$/.test(code) && parsed > 0 && parsed <= 2147483647 ? parsed : null
})
const fileIssue = computed(() => {
  if (!file.value) return ''
  if (!file.value.name.toLowerCase().endsWith('.apk')) return '请选择 .apk 文件。'
  if (file.value.size === 0 || file.value.size > androidApkLimit) return 'APK 文件大小须在 1 字节到 512 MiB 之间。'
  return ''
})
const uploadReady = computed(() =>
  !!file.value && !fileIssue.value && releaseCode.value !== null && !!versionName.value.trim()
)

function close() {
  controller?.abort()
  emit('close')
}

onBeforeUnmount(() => controller?.abort())

async function submit() {
  if (busy.value) return
  const release = props.release
  error.value = ''
  busy.value = true
  try {
    if (props.mode === 'upload') {
      if (!uploadReady.value || !file.value || releaseCode.value === null) return
      const size = file.value.size
      controller = new AbortController()
      const saved = await uploadAndroidRelease(
        file.value, releaseCode.value, versionName.value.trim(), controller.signal,
        loaded => { progress.value = Math.min(100, Math.round(100 * loaded / size)) }
      )
      emit('saved', saved)
    } else if (release && props.mode === 'edit') {
      emit('saved', await updateAndroidRelease(release.versionCode, notes.value, published.value))
    } else if (release && props.mode === 'delete') {
      await deleteAndroidRelease(release.versionCode)
      emit('deleted', release.versionCode)
    }
  } catch (failure) {
    if (controller?.signal.aborted !== true) error.value = androidReleaseError(failure)
  } finally {
    controller = undefined
    busy.value = false
  }
}
</script>

<template>
  <v-dialog :model-value="true" :persistent="busy" max-width="560" @update:model-value="value => !value && close()">
    <v-card rounded="lg">
      <v-card-item :title="title" :subtitle="release?.versionName" />
      <v-form @submit.prevent="submit">
        <v-card-text class="d-flex flex-column ga-3">
          <template v-if="mode === 'upload'">
            <v-text-field
              v-model="versionName" label="版本名称" placeholder="1.0.0"
              variant="outlined" maxlength="80" hide-details="auto" :disabled="busy"
            />
            <v-text-field
              v-model="versionCode" label="版本号（versionCode）" placeholder="1"
              variant="outlined" inputmode="numeric" hint="填写 APK 构建时的整数版本号" persistent-hint :disabled="busy"
            />
            <v-file-input
              v-model="file" label="APK 文件" accept=".apk,application/vnd.android.package-archive"
              variant="outlined" show-size :error-messages="fileIssue" hint="最大 512 MiB" persistent-hint :disabled="busy"
            />
            <v-sheet v-if="busy">
              <v-progress-linear
                :model-value="progress" :indeterminate="progress === 100"
                color="primary" aria-label="APK 上传进度" class="mb-2"
              />
              {{ progress === 100 ? '正在校验 APK…' : `正在上传 ${progress}%` }}
            </v-sheet>
          </template>
          <template v-else-if="mode === 'edit'">
            <v-textarea
              v-model="notes" label="版本说明" variant="outlined" rows="4" maxlength="4000"
              hide-details="auto" :disabled="busy"
            />
            <v-switch
              v-model="published" label="公开下载" color="primary" hide-details
              :disabled="busy"
            />
          </template>
          <v-alert
            v-else
            type="warning"
            variant="tonal"
            text="APK 和版本说明将永久删除，已有的下载链接将失效。"
          />
          <v-alert v-if="error" type="error" variant="tonal" :text="error" />
        </v-card-text>
        <v-card-actions class="pt-0 px-6 pb-4">
          <v-spacer />
          <v-btn variant="text" :disabled="busy && mode !== 'upload'" @click="close">
            {{ busy && mode === 'upload' ? '取消上传' : '取消' }}
          </v-btn>
          <v-btn
            type="submit" variant="flat" :color="mode === 'delete' ? 'error' : 'primary'" :loading="busy"
            :disabled="mode === 'upload' && !uploadReady"
          >
            {{ mode === 'upload' ? '上传为草稿' : mode === 'edit' ? '保存' : '永久删除' }}
          </v-btn>
        </v-card-actions>
      </v-form>
    </v-card>
  </v-dialog>
</template>
