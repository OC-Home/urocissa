<script setup lang="ts">
import { ref } from 'vue'

const password = defineModel<string>({ required: true })
defineProps<{ label: string; current?: boolean }>()
const visible = ref(false)
</script>

<template>
  <v-text-field
    v-model="password"
    :type="visible ? 'text' : 'password'"
    :label="label"
    :autocomplete="current ? 'current-password' : 'new-password'"
    prepend-inner-icon="mdi-lock-outline"
    variant="outlined"
    rounded="lg"
    hide-details="auto"
    required
  >
    <template #append-inner>
      <v-btn
        variant="text" size="small"
        :icon="visible ? 'mdi-eye-off-outline' : 'mdi-eye-outline'"
        :aria-label="(visible ? '隐藏' : '显示') + label"
        @click="visible = !visible"
      />
    </template>
  </v-text-field>
</template>
