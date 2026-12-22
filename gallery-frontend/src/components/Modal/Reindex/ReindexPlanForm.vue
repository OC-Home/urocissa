<script setup lang="ts">
import { computed, shallowRef } from 'vue'
import type { ReindexOperation } from '@/api/reindex'
import { isDangerousReindexPlan, SAFE_REINDEX_OPERATIONS } from '@/api/reindex'
import ReindexOptionRow from './ReindexOptionRow.vue'

interface ReindexOptionDefinition {
  operation: ReindexOperation
  title: string
  description: string
  applicability: string
  danger?: boolean
}

interface ReindexOptionGroup {
  title: string
  options: ReindexOptionDefinition[]
  danger?: boolean
}

defineProps<{
  targetCount: number
  submitting: boolean
}>()

const emit = defineEmits<{
  submit: [operations: ReindexOperation[]]
}>()

const optionGroups: ReindexOptionGroup[] = [
  {
    title: '元数据',
    options: [
      {
        operation: 'exif',
        title: 'EXIF 与视频流元数据',
        description: '从已导入的原始文件读取图片 EXIF 或视频流元数据。',
        applicability: '图片和视频'
      },
      {
        operation: 'dimensions',
        title: '宽高尺寸',
        description: '根据媒体的实际显示方向重新计算宽度和高度。',
        applicability: '图片和视频'
      },
      {
        operation: 'fileSize',
        title: '文件大小',
        description: '重新读取已导入的原始文件大小。',
        applicability: '图片和视频'
      }
    ]
  },
  {
    title: '预览与视觉特征',
    options: [
      {
        operation: 'thumbnail',
        title: '缩略图',
        description: '重新生成 JPEG 预览。勾选视觉哈希后才会同时更新哈希。',
        applicability: '图片和视频'
      },
      {
        operation: 'visualHashes',
        title: '视觉哈希',
        description: '使用选定的预览重新计算 ThumbHash 和图片感知哈希。',
        applicability: '图片和视频'
      }
    ]
  },
  {
    title: '视频',
    options: [
      {
        operation: 'videoCompression',
        title: '视频压缩',
        description: '重新生成网页播放用的 MP4。需要更新缩略图时，请同时勾选缩略图。',
        applicability: '仅视频'
      }
    ]
  },
  {
    title: '危险操作',
    danger: true,
    options: [
      {
        operation: 'clearTags',
        title: '清空所有标签',
        description: '任务提交结果时，永久移除每项媒体上的所有标签。',
        applicability: '图片和视频',
        danger: true
      }
    ]
  }
]

const selectedOperations = shallowRef<ReindexOperation[]>([...SAFE_REINDEX_OPERATIONS])
const attemptedSubmit = shallowRef(false)
const isDangerous = computed(() => isDangerousReindexPlan(selectedOperations.value))

const hasOperation = (operation: ReindexOperation): boolean =>
  selectedOperations.value.includes(operation)

const setOperation = (operation: ReindexOperation, selected: boolean) => {
  const next = new Set(selectedOperations.value)
  if (selected) next.add(operation)
  else next.delete(operation)
  selectedOperations.value = [...next]
}

const submitPlan = () => {
  attemptedSubmit.value = true
  if (selectedOperations.value.length === 0) return
  emit('submit', [...selectedOperations.value])
}
</script>

<template>
  <v-form @submit.prevent="submitPlan">
    <v-list bg-color="transparent" class="pa-0 mb-4">
      <v-list-item
        title="选择要重建的内容"
        :subtitle="`已选择 ${targetCount.toLocaleString('zh-CN')} 项媒体`"
        lines="two"
        class="px-0"
      >
        <template #prepend>
          <v-avatar color="primary" variant="tonal" size="42">
            <v-icon icon="mdi-image-sync-outline" />
          </v-avatar>
        </template>
      </v-list-item>
    </v-list>

    <v-list
      v-for="group in optionGroups"
      :key="group.title"
      border
      rounded="lg"
      bg-color="transparent"
      :lines="false"
      class="pa-0 mb-4"
    >
      <v-list-subheader
        :title="group.title"
        :color="group.danger === true ? 'error' : undefined"
      />
      <v-divider />

      <template v-for="(option, index) in group.options" :key="option.operation">
        <ReindexOptionRow
          :model-value="hasOperation(option.operation)"
          :title="option.title"
          :description="option.description"
          :applicability="option.applicability"
          :danger="option.danger"
          @update:model-value="setOperation(option.operation, $event)"
        />
        <v-divider v-if="index < group.options.length - 1" />
      </template>
    </v-list>

    <v-alert
      v-if="hasOperation('videoCompression')"
      type="warning"
      variant="tonal"
      density="compact"
      class="mb-3"
      icon="mdi-alert-outline"
      text="静态 GIF 可能会转换为图片。转换时始终会重新生成全部图片元数据、缩略图和视觉哈希，即使未勾选对应选项。"
    />

    <v-alert
      v-if="isDangerous"
      type="error"
      variant="tonal"
      density="compact"
      class="mb-3"
      icon="mdi-delete-alert-outline"
      :text="`任务提交结果时，将清空这 ${targetCount.toLocaleString('zh-CN')} 项媒体的所有标签。此操作无法撤销。`"
    />

    <v-alert
      v-if="attemptedSubmit && selectedOperations.length === 0"
      type="warning"
      variant="tonal"
      density="compact"
      class="mb-3"
      text="请至少选择一项操作再创建任务。"
    />

    <v-card-actions class="pa-0 pt-2">
      <v-spacer />
      <v-btn
        type="submit"
        :color="isDangerous ? 'error' : 'primary'"
        :loading="submitting"
        :disabled="submitting"
        prepend-icon="mdi-play"
        :text="isDangerous ? '创建任务并清空标签' : '创建重建索引任务'"
      />
    </v-card-actions>
  </v-form>
</template>
