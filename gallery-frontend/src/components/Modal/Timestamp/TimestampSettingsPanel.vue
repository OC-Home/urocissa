<script setup lang="ts">
import { formatTimestamp, type TimestampMode, type TimestampRow } from '@/api/editTimestamps'
import TimestampDateForm from './TimestampDateForm.vue'
import type { LocalFields } from './dateFields'

defineProps<{
  single: boolean
  disabled: boolean
  invalidDate: boolean
  invalidInterval: boolean
  anchor: TimestampRow | null
}>()
const local = defineModel<LocalFields>('local', { required: true })
const offset = defineModel<number>('offset', { required: true })
const mode = defineModel<TimestampMode>('mode', { required: true })
const interval = defineModel<string>('interval', { required: true })
const unit = defineModel<number>('unit', { required: true })
const modes = [
  { value: 'reorder', label: '重新排序', hint: '按文件名或时间排序，原有时间戳的位置固定' },
  { value: 'uniform', label: '统一设置', hint: '为所有文件设置相同的时间戳' },
  { value: 'incremental', label: '按间隔递增', hint: '从起始时间开始，每个文件比前一个晚一个设定间隔' },
  { value: 'shift', label: '整体平移', hint: '为基准文件设置新时间，其他文件按相同的时间差调整' }
]
const units = [
  { title: '毫秒（ms）', value: 1 },
  { title: '秒（s）', value: 1000 },
  { title: '分钟（min）', value: 60_000 },
  { title: '小时（h）', value: 3_600_000 }
]
</script>

<template>
  <v-btn-toggle
    v-if="!single"
    v-model="mode"
    mandatory
    density="compact"
    color="primary"
    class="mb-3"
    aria-label="时间戳修改方式"
    :disabled="disabled"
  >
    <v-btn
      v-for="option in modes"
      :key="option.value"
      :value="option.value"
      :aria-pressed="mode === option.value"
      class="px-2 px-sm-3 text-label-medium"
      size="small"
    >
      {{ option.label }}
      <v-tooltip activator="parent" location="bottom" :text="option.hint" />
    </v-btn>
  </v-btn-toggle>
  <v-alert v-if="mode === 'reorder'" type="info" density="compact" variant="tonal">
    按文件名或时间戳对表格排序。每个文件将使用排序后所在位置的原时间戳。
  </v-alert>
  <template v-else>
    <TimestampDateForm
      v-model:local="local"
      v-model:offset="offset"
      :disabled="disabled"
      :invalid="invalidDate"
    />
    <v-divider v-if="!single" class="my-4" />
    <v-row v-if="mode === 'incremental'" density="comfortable" class="mt-2 align-center">
      <v-col cols="5">
        <v-text-field
          v-model="interval"
          label="间隔"
          type="number"
          min="1"
          variant="outlined"
          density="compact"
          :disabled="disabled"
          :error="invalidInterval"
          hide-details
        />
      </v-col>
      <v-col cols="7" sm="5">
        <v-select
          v-model="unit"
          :items="units"
          label="单位"
          variant="outlined"
          density="compact"
          :disabled="disabled"
          hide-details
        />
      </v-col>
      <v-col v-if="invalidInterval" cols="12">
        <v-alert type="error" density="compact" variant="tonal">
          请输入大于零的间隔，并确保所有日期都在有效范围内。
        </v-alert>
      </v-col>
    </v-row>
    <template v-if="mode === 'shift'">
      <v-alert v-if="!anchor" type="info" density="compact" variant="tonal">
        点击表格中的一行，将该文件选为基准。
      </v-alert>
      <v-alert v-else type="success" density="compact" variant="tonal">
        <v-sheet color="transparent" class="text-body-medium text-break">
          基准文件： <strong>{{ anchor.filename }}</strong>
        </v-sheet>
        <v-sheet color="transparent" class="text-body-small">
          原始时间： {{ formatTimestamp(anchor.timestamp, offset) }}
        </v-sheet>
      </v-alert>
    </template>
  </template>
</template>
