<script setup lang="ts">
import type { WriteBehindConfig } from '@/api/config'

const writeBehind = defineModel<WriteBehindConfig>({ required: true })

const intervalRules = [
  (value: number) => (value >= 100 && value <= 60_000) || '请输入 100 至 60,000 毫秒'
]
const softRules = [
  (value: number) => value > 0 || '必须大于 0',
  (value: number) => value < writeBehind.value.hardLimitMiB || '必须小于硬限制'
]
const hardRules = [
  (value: number) => value <= 256 || '不能超过 256 MiB',
  (value: number) => value > writeBehind.value.softLimitMiB || '必须大于软限制'
]
</script>

<template>
  <v-list-item
    title="延迟写入"
    subtitle="修改先写入内存。程序崩溃或断电可能导致尚未保存的修改丢失。"
  />
  <v-list-item>
    <v-sheet class="write-behind-grid w-100">
      <v-number-input
        v-model="writeBehind.flushIntervalMs"
        label="写入间隔 (ms)"
        :min="100"
        :max="60000"
        :rules="intervalRules"
        variant="outlined"
        density="compact"
      />
      <v-number-input
        v-model="writeBehind.softLimitMiB"
        label="软限制 (MiB)"
        :min="1"
        :max="255"
        :rules="softRules"
        variant="outlined"
        density="compact"
      />
      <v-number-input
        v-model="writeBehind.hardLimitMiB"
        label="硬限制 (MiB)"
        :min="2"
        :max="256"
        :rules="hardRules"
        variant="outlined"
        density="compact"
      />
    </v-sheet>
  </v-list-item>
</template>

<style scoped>
.write-behind-grid {
  display: grid;
  gap: 12px;
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  padding-block: 8px;
}
</style>
