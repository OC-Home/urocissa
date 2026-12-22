<script setup lang="ts">
import HomeMain from '@/components/Home/HomeMain.vue'
import PageTemplate from './PageLayout/PageTemplate.vue'

defineProps<{ basicString: string }>()
</script>

<template>
  <PageTemplate preset="full">
    <template #content>
      <HomeMain :basic-string="basicString" />
    </template>
  </PageTemplate>
</template>
