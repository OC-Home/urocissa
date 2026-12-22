<script lang="ts" setup>
import { computed } from 'vue'
import { useDisplay } from 'vuetify'
import { useCollectionStore } from '@/store/collectionStore'
import { usePrefetchStore } from '@/store/prefetchStore'
import BatchMenu from '@Menu/BatchMenu.vue'
import { useRoute } from 'vue-router'
import { getIsolationIdByRoute } from '@utils/getter'
import LeaveEdit from '@Menu/MenuButton/BtnLeaveEdit.vue'
import SelectAll from '@Menu/MenuButton/BtnSelectAll.vue'
import SelectClear from '@Menu/MenuButton/BtnSelectClear.vue'
import SelectInverse from '@Menu/MenuButton/BtnSelectInverse.vue'

const props = defineProps<{
  showAlbumOrganizer?: boolean
  albumOrganizerDisabled?: boolean
  albumOrganizerOpen?: boolean
}>()
const emit = defineEmits<{ organize: [] }>()

const route = useRoute()
const isolationId = getIsolationIdByRoute(route)
const { smAndDown } = useDisplay()
const collectionStore = useCollectionStore(isolationId)
const prefetchStore = usePrefetchStore(isolationId)
const count = computed(() => collectionStore.selectedCount(prefetchStore.dataLength))
const compact = computed(() => props.showAlbumOrganizer && smAndDown.value)
</script>

<template>
  <v-toolbar color="surface" :density="compact ? 'comfortable' : 'default'">
    <LeaveEdit />
    <v-sheet class="text-body-medium font-weight-medium" aria-live="polite">
      已选 {{ count.toLocaleString() }} 项
    </v-sheet>
    <v-spacer />
    <SelectInverse v-if="!compact" :isolation-id="isolationId" />
    <SelectAll
      v-if="prefetchStore.dataLength === 0 || prefetchStore.dataLength !== count"
      :isolation-id="isolationId"
    />
    <SelectClear v-else :isolation-id="isolationId" />
    <v-btn
      v-if="showAlbumOrganizer"
      color="primary"
      variant="flat"
      rounded="lg"
      :size="compact ? 'small' : 'default'"
      :prepend-icon="compact ? undefined : 'mdi-image-album'"
      :disabled="albumOrganizerDisabled || count === 0"
      :aria-expanded="albumOrganizerOpen === true"
      aria-controls="album-organizer"
      @click="emit('organize')"
    >
      添加到相册
    </v-btn>
    <BatchMenu :show-invert-selection="compact" />
  </v-toolbar>
</template>
