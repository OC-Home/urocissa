<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { accountApi } from '@/store/session'
import { useMessageStore } from '@/store/messageStore'

interface HistoryItem {
  hash: string
  deletedAt: number
  blocked: boolean
  present: boolean
  name: string | null
}

interface HistoryPage {
  items: HistoryItem[]
  next: string | null
  scanned: number
}

const rows = ref<HistoryItem[]>([])
const selected = ref<string[]>([])
const mode = ref<'all' | 'reappeared'>('all')
const busy = ref(false)
const acted = ref(false)
const failed = ref(false)
const confirm = ref(false)
const saving = ref(false)
const next = ref<string | null>(null)
const scanned = ref(0)
const messages = useMessageStore('mainId')
const date = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium', timeStyle: 'short' })
let active: AbortController | undefined

onBeforeUnmount(() => active?.abort())

async function load(reset: boolean, target = mode.value) {
  active?.abort()
  const request = new AbortController()
  active = request
  busy.value = true
  failed.value = false
  acted.value = true
  mode.value = target
  if (reset) {
    rows.value = []
    selected.value = []
    scanned.value = 0
    next.value = null
  }
  try {
    do {
      const { data } = await accountApi.get<HistoryPage>('/api/admin/media-deletions', {
        params: { after: next.value ?? undefined, reappeared: target === 'reappeared' },
        signal: request.signal
      })
      if (active !== request) return
      rows.value.push(...data.items)
      scanned.value += data.scanned
      next.value = data.next
    } while (target === 'reappeared' && next.value !== null)
  } catch {
    if (!request.signal.aborted) failed.value = true
  } finally {
    if (active === request) busy.value = false
  }
}

async function allow(item: HistoryItem) {
  saving.value = true
  try {
    await accountApi.put('/api/admin/media-deletions/' + item.hash + '/allow', {
      deletedAt: item.deletedAt
    })
    item.blocked = false
    messages.success('已允许重新同步')
  } catch {
    messages.error('无法解除拦截，请刷新删除记录后重试')
  } finally {
    saving.value = false
  }
}

async function trash() {
  saving.value = true
  try {
    await accountApi.post('/api/admin/media-deletions/trash', { hashes: selected.value })
    const removed = new Set(selected.value)
    if (mode.value === 'reappeared') rows.value = rows.value.filter(row => !removed.has(row.hash))
    else for (const row of rows.value) if (removed.has(row.hash)) row.present = false
    selected.value = []
    confirm.value = false
    messages.success('已移入回收站')
  } catch {
    messages.error('无法移入回收站，请重新检查图库后重试')
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <v-sheet class="d-flex flex-wrap align-center ga-2 mb-4">
    <v-btn variant="tonal" :disabled="saving" @click="load(true, 'all')">查看删除记录</v-btn>
    <v-btn
      color="primary" prepend-icon="mdi-magnify" :loading="busy && mode === 'reappeared'"
      :disabled="saving" @click="load(true, 'reappeared')"
    >检查重新出现的素材</v-btn>
    <v-btn
      v-if="selected.length" color="error" variant="tonal" :disabled="saving"
      @click="confirm = true"
    >移入回收站（{{ selected.length }}）</v-btn>
  </v-sheet>
  <v-progress-linear v-if="busy" indeterminate color="primary" aria-label="正在检查删除记录" />
  <v-alert v-if="failed" type="error" variant="tonal" title="删除记录查询失败" class="mt-3">
    <template #append><v-btn variant="text" @click="load(false)">重试</v-btn></template>
  </v-alert>
  <v-sheet v-if="acted" class="text-body-small my-3" aria-live="polite">
    已检查 {{ scanned }} 条删除记录{{ mode === 'reappeared' ? '，找到 ' + rows.length + ' 项' : '' }}
  </v-sheet>
  <v-empty-state
    v-if="acted && !busy && !failed && !rows.length" icon="mdi-magnify"
    :title="mode === 'reappeared' ? '没有找到重新出现的素材' : '暂无删除记录'"
  />
  <v-virtual-scroll
    v-if="rows.length" :items="rows" height="min(55vh, 650px)" class="border rounded-lg"
  >
    <template #default="{ item }">
      <v-list-item lines="two" :title="item.name ?? item.hash" class="border-b">
        <template v-if="item.present" #prepend>
          <v-checkbox-btn
            v-model="selected" :value="item.hash" :aria-label="'选择 ' + (item.name ?? item.hash)"
            :disabled="saving || (selected.length >= 256 && !selected.includes(item.hash))"
          />
        </template>
        <template #subtitle>
          {{ date.format(item.deletedAt) }} · {{ item.blocked ? '阻止同步' : '允许同步' }}
        </template>
        <template #append>
          <v-btn
            v-if="item.present" :aria-label="'预览 ' + (item.name ?? item.hash)"
            :to="{ name: 'allViewPage', params: { hash: item.hash } }"
            icon="mdi-image-outline" variant="text" size="small"
          />
          <v-btn
            v-if="item.blocked" :aria-label="'允许重新同步 ' + (item.name ?? item.hash)"
            icon="mdi-cloud-check-outline" variant="text" size="small" :disabled="saving"
            @click="allow(item)"
          />
        </template>
      </v-list-item>
    </template>
  </v-virtual-scroll>
  <v-btn v-if="mode === 'all' && next && !busy" variant="text" class="mt-2" @click="load(false)">
    加载更多
  </v-btn>
  <v-dialog v-model="confirm" max-width="440" :persistent="saving">
    <v-card title="移入回收站">
      <v-card-text>将选中的 {{ selected.length }} 项素材移入图库回收站？</v-card-text>
      <v-card-actions>
        <v-spacer />
        <v-btn :disabled="saving" @click="confirm = false">取消</v-btn>
        <v-btn color="error" :loading="saving" @click="trash">移入回收站</v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>
