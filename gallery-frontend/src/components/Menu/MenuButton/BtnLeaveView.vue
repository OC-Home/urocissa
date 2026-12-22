<template>
  <v-btn icon="mdi mdi-arrow-left" aria-label="返回上一页" @click="router.back()" />
</template>
<script setup lang="ts">
import { useRouter } from 'vue-router'

const router = useRouter()
</script>
