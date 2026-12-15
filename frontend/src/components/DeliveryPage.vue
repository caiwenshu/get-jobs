<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from 'vue'
import { request, utcTime } from '../api'
import { progressText } from '../types'
const props = defineProps<{
  accountId: string
  activeTask?: any
  busy: boolean
}>()
const emit = defineEmits<{
  start: []
  stop: []
  updated: []
  job: [id: string, matchId: string]
}>()
const data = ref<any>(null),
  loading = ref(false),
  saving = ref(false),
  error = ref(''),
  notice = ref('')
const labels: Record<string, string> = {
  reserved: '已预占',
  attempting: '正在联系',
  sent: '已确认发送',
  unknown: '待人工核验',
  existing: '已有沟通',
  failed: '未发送',
}
const canStart = computed(
  () =>
    data.value?.ready &&
    data.value.items.length > 0 &&
    !data.value.quota?.unknown &&
    !error.value &&
    !props.activeTask &&
    !props.busy &&
    !loading.value &&
    !saving.value,
)
const displayItems = computed(() =>
  props.activeTask?.kind === 'deliver' &&
  Array.isArray(props.activeTask.details?.snapshot?.candidates)
    ? props.activeTask.details.snapshot.candidates
    : (data.value?.items ?? []),
)
let controller: AbortController | undefined,
  timer: ReturnType<typeof setTimeout> | undefined
async function load() {
  clearTimeout(timer)
  controller?.abort()
  const id = props.accountId,
    local = new AbortController()
  controller = local
  if (!id) {
    data.value = null
    loading.value = false
    controller = undefined
    return
  }
  loading.value = true
  try {
    const response = await request(
      `/delivery?account_id=${encodeURIComponent(id)}`,
      'GET',
      undefined,
      local.signal,
    )
    if (id === props.accountId && controller === local) {
      data.value = response
      error.value = ''
    }
  } catch (e) {
    if (!local.signal.aborted)
      error.value = e instanceof Error ? e.message : String(e)
  } finally {
    if (controller === local) {
      controller = undefined
      loading.value = false
      if (props.activeTask?.kind === 'deliver')
        timer = setTimeout(() => void load(), 3000)
    }
  }
}
async function resolve(id: string, sent: boolean) {
  const accountId = props.accountId
  saving.value = true
  error.value = ''
  notice.value = ''
  try {
    await request(`/delivery/${encodeURIComponent(id)}/resolve`, 'POST', {
      account_id: accountId,
      sent,
    })
    if (props.accountId !== accountId) return
    notice.value = sent
      ? '已记录为人工确认发送，保留去重和额度。'
      : '已记录为确认未发送，释放去重和额度；下次点击启动才会重试。'
    await load()
    emit('updated')
    await nextTick()
    document.getElementById('delivery-notice')?.focus()
  } catch (e) {
    if (props.accountId !== accountId) return
    error.value = e instanceof Error ? e.message : String(e)
    await nextTick()
    document.getElementById('delivery-error')?.focus()
  } finally {
    saving.value = false
  }
}
watch(
  () => props.accountId,
  () => {
    data.value = null
    notice.value = ''
    error.value = ''
    void load()
  },
  { immediate: true },
)
watch(
  () => [props.activeTask?.id, props.activeTask?.state],
  () => void load(),
)
onUnmounted(() => {
  controller?.abort()
  clearTimeout(timer)
})
</script>
<template>
  <div class="delivery-page">
    <div
      v-if="error"
      id="delivery-error"
      class="feedback error-feedback"
      role="alert"
      tabindex="-1"
    >
      {{ error }}
    </div>
    <p
      v-if="notice"
      id="delivery-notice"
      class="feedback success-feedback"
      role="status"
      tabindex="-1"
    >
      {{ notice }}
    </p>
    <section class="panel" aria-labelledby="delivery-controls-title">
      <div class="panel-heading">
        <div>
          <h2 id="delivery-controls-title">一键投递达标职位</h2>
          <p>
            发送当前评分中的个性化首次问候。HR 回复后，请本人在 Boss
            发送附件简历、沟通并推进面试。
          </p>
        </div>
        <button
          type="button"
          class="button secondary"
          :disabled="loading || saving || !accountId"
          @click="load"
        >
          刷新候选与记录
        </button>
      </div>
      <div class="panel-body">
        <div
          v-if="data?.quota"
          class="delivery-quota"
          aria-label="今日投递额度"
        >
          <div>
            <span>已确认发送</span><strong>{{ data.quota.sent }}</strong>
          </div>
          <div>
            <span>已占用 / 每日限额</span
            ><strong>{{ data.quota.used }} / {{ data.quota.limit }}</strong>
          </div>
          <div>
            <span>待核验</span><strong>{{ data.quota.unknown }}</strong>
          </div>
          <div>
            <span>本轮候选</span><strong>{{ data.items.length }}</strong>
          </div>
        </div>
        <p v-if="data?.quota" class="note">
          {{ data.quota.day }} · 北京时间自然日。本轮最多
          {{ data.round_limit }} 个，今日剩余
          {{ data.quota.remaining }} 个。预占和待核验也占额度。
        </p>
        <p v-if="data?.quota?.unknown" class="note" role="status">
          今日有发送结果待核验，请先停止任务并在下方核验，再开启新一轮。
        </p>
        <p v-if="data && !data.ready" role="status" class="note">
          {{ data.reason }}
        </p>
        <p v-else-if="data && !data.items.length" role="status" class="note">
          暂无可投递职位。
          {{ data.quota?.remaining === 0 ? '今日投递额度已用完。' : data.excluded?.length ? '请查看下方逐职位排除原因，补齐资料或调整配置后刷新。' : '请确认已采集职位，并有当前简历与规则下的有效评分。' }}
        </p>
        <details v-if="data?.excluded?.length">
          <summary>未进入候选的职位（{{ data.excluded_count }}）</summary>
          <p class="note">展示有对应评分记录的职位检查结果，最多 100 条。招聘者资料缺失需补采；仅调整分数或覆盖率门槛无需重新评分。</p>
          <ul>
            <li v-for="row in data.excluded" :key="row.job_id">
              <button type="button" class="text-button" @click="emit('job', row.job_id, row.match_id)">{{ row.title }}</button>
              <span> · {{ row.company || '公司待补充' }}</span>
              <p>{{ row.reason }}</p>
            </li>
          </ul>
        </details>
        <div class="execution-actions">
          <button
            type="button"
            class="button primary"
            :disabled="!canStart"
            @click="emit('start')"
          >
            一键投递达标职位
          </button>
          <button
            v-if="activeTask"
            type="button"
            class="button danger"
            :disabled="busy || saving"
            @click="emit('stop')"
          >
            停止当前任务
          </button>
          <span v-if="loading" role="status">正在读取本地候选…</span>
        </div>
        <p v-if="activeTask" role="status" aria-live="polite" class="note">
          {{
            activeTask.kind === 'deliver'
              ? `正在投递 · ${progressText(activeTask)}`
              : '账户已有其他任务，请等待结束或主动停止。'
          }}
        </p>
        <p class="note">
          按分数从高到低执行，发送前复核简历、规则、黑名单及实时职位内容。只处理本轮候选，不搜索新岗位凑额度；同一招聘者只发一次开场白。
        </p>
      </div>
    </section>
    <section class="panel section" aria-labelledby="delivery-candidates-title">
      <div class="panel-heading">
        <div>
          <h2 id="delivery-candidates-title">本轮候选与首次问候</h2>
          <p>可先核对实际发送文案。刷新和查看页面不会产生投递。</p>
        </div>
      </div>
      <div
        v-if="displayItems.length"
        class="table-wrapper"
        tabindex="0"
        role="region"
        aria-label="本轮投递候选"
      >
        <table>
          <caption class="visually-hidden">
            符合条件且未被投递历史阻止的岗位
          </caption>
          <thead>
            <tr>
              <th scope="col">职位 / 公司</th>
              <th scope="col">评分</th>
              <th scope="col">首次问候</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="item in displayItems" :key="item.job.id">
              <th scope="row">
                <button
                  type="button"
                  class="text-button"
                  @click="emit('job', item.job.id, item.matching.id)"
                >
                  {{ item.job.title }}
                </button>
                <p>{{ item.job.company }} · {{ item.job.recruiter }}</p>
                <a
                  :href="item.job.url"
                  target="_blank"
                  rel="noopener noreferrer"
                  >在 Boss 查看</a
                >
              </th>
              <td data-label="评分">{{ item.matching.score }}</td>
              <td data-label="首次问候" class="greeting-copy">
                {{ item.matching.result.assessment.greeting }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <p v-else class="panel-body note">还没有本轮候选。</p>
    </section>
    <section class="panel section" aria-labelledby="delivery-history-title">
      <div class="panel-heading">
        <div>
          <h2 id="delivery-history-title">投递记录</h2>
          <p>
            最近 200 条。待核验时先到 Boss 核对自定义文案。
            若仅发出平台默认问候，请本人补充后再确认已发送，勿确认未发送后重投。
          </p>
        </div>
      </div>
      <div
        v-if="data?.history?.length"
        class="table-wrapper"
        tabindex="0"
        role="region"
        aria-label="首次投递记录"
      >
        <table>
          <caption class="visually-hidden">
            包含发送状态、原因及人工核验操作
          </caption>
          <thead>
            <tr>
              <th scope="col">职位 / 公司</th>
              <th scope="col">状态</th>
              <th scope="col">时间与说明</th>
              <th scope="col">核验</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in data.history" :key="row.id">
              <th scope="row">
                <a
                  :href="row.job_snapshot.url"
                  target="_blank"
                  rel="noopener noreferrer"
                  >{{ row.job_snapshot.title }}</a
                >
                <p>{{ row.job_snapshot.company }}</p>
              </th>
              <td data-label="状态">
                <span
                  class="pill"
                  :class="
                    row.state === 'sent'
                      ? 'green'
                      : row.state === 'unknown'
                        ? 'amber'
                        : 'muted'
                  "
                  >{{ labels[row.state] || row.state }}</span
                >
              </td>
              <td data-label="时间与说明">
                {{ utcTime(row.created_at) }}
                <p>{{ row.reason }}</p>
                <details>
                  <summary>本次自定义文案</summary>
                  <p class="greeting-copy">{{ row.greeting }}</p>
                  <p>这是本次拟发送的文案，是否发出请结合发送状态与 Boss 会话核对。</p>
                </details>
              </td>
              <td data-label="核验">
                <div v-if="row.state === 'unknown'" class="delivery-resolve">
                  <button
                    type="button"
                    class="button secondary"
                    :disabled="!!activeTask || saving || busy"
                    @click="resolve(row.id, true)"
                  >
                    确认已发送</button
                  ><button
                    type="button"
                    class="text-button"
                    :disabled="!!activeTask || saving || busy"
                    @click="resolve(row.id, false)"
                  >
                    确认未发送
                  </button>
                </div>
                <span v-else>—</span>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <p v-else class="panel-body note">暂无投递记录。</p>
    </section>
  </div>
</template>
<style scoped>
.delivery-quota {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(130px, 1fr));
  gap: 16px;
  margin-block-end: 20px;
}
.delivery-quota div {
  display: grid;
  gap: 8px;
  padding: 18px;
  background: var(--surface-soft, #f5f8fc);
  border-radius: 12px;
}
.delivery-quota span {
  color: #66758a;
  font-size: 13px;
}
.delivery-quota strong {
  font-size: 26px;
}
.greeting-copy {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  min-inline-size: 200px;
  max-inline-size: 600px;
}
.delivery-resolve {
  display: grid;
  gap: 12px;
}
.delivery-page table p {
  font-weight: 400;
  margin-block: 6px;
  color: #66758a;
}
.delivery-page details {
  margin-block: 10px;
}
.delivery-page summary {
  cursor: pointer;
}
</style>
