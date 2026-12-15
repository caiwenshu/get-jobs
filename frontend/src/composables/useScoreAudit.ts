import { computed, nextTick, onUnmounted, reactive, ref, watch } from 'vue'
import { request } from '../api'
export interface ScoreAuditProps {
  accountId: string
  active: boolean
  initialKey?: string
}
export function useScoreAudit(props: ScoreAuditProps, onChanged: () => void) {
  const tab = ref('records'),
    detailTab = ref('result')
  const loading = ref(false),
    saving = ref(false),
    detailLoading = ref(false)
  const error = ref(''),
    notice = ref(''),
    rows = ref<any[]>([]),
    total = ref(0),
    page = ref(1)
  const query = ref(''),
    outcome = ref(''),
    reviewState = ref('')
  const selected = ref<any>(null),
    promptData = ref<any>(null)
  const promptTitle = ref(''),
    promptContent = ref('')
  const review = reactive({ reviewed: false })
  const promptDrafts = new Map<string, { title: string; content: string }>()
  let listController: AbortController | undefined,
    detailController: AbortController | undefined
  let generation = 0,
    detailGeneration = 0,
    loadedAccount = ''
  let promptGeneration = 0
  const statusLabels: Record<string, string> = {
    running: '执行中',
    success: '已评分',
    failed: '失败',
    cancelled: '已停止',
    succeeded: '已返回',
  }
  const reviewLabels: Record<string, string> = {
    pending: '未核查',
    checked: '已核查',
  }
  const audit = computed(() => selected.value?.audit)
  const call = computed(() => selected.value?.call)
  const assessment = computed(() => audit.value?.result_json?.assessment)
  const profile = computed(() => {
    try {
      return JSON.parse(
        call.value?.request_json?.messages?.find((m: any) => m.role === 'user')
          ?.content || '{}',
      ).resume_profile
    } catch {
      return null
    }
  })
  const pretty = (value: unknown) =>
    value == null ? '未记录' : JSON.stringify(value, null, 2)
  const shortHash = (value: string | undefined) =>
    value?.slice(0, 12) || '未记录'
  async function loadRows() {
    if (!props.accountId || !props.active) return
    const id = props.accountId,
      version = ++generation
    listController?.abort()
    const local = new AbortController()
    listController = local
    loading.value = true
    error.value = ''
    try {
      const q = new URLSearchParams({
        account_id: id,
        query: query.value,
        outcome: outcome.value,
        review_state: reviewState.value,
        page: String(page.value),
      })
      const data = await request(
        `/score-audits?${q}`,
        'GET',
        undefined,
        local.signal,
      )
      if (version !== generation || id !== props.accountId) return
      rows.value = data.items
      total.value = data.total
    } catch (e) {
      if (!local.signal.aborted) error.value = (e as Error).message
    } finally {
      if (version === generation) loading.value = false
    }
  }
  async function loadPrompts(reset = false) {
    const id = props.accountId,
      version = ++promptGeneration
    const data = await request(
      `/ai/prompts?account_id=${encodeURIComponent(id)}`,
    )
    if (id !== props.accountId || version !== promptGeneration) return
    promptData.value = data
    if (reset) {
      const draft = promptDrafts.get(id)
      promptContent.value = draft?.content ?? data.active.content
      promptTitle.value = draft?.title ?? `${data.active.title} · 校准`
    }
  }
  async function open(key: string) {
    detailController?.abort()
    selected.value = null
    const id = props.accountId,
      version = ++detailGeneration
    const local = new AbortController()
    detailController = local
    detailLoading.value = true
    error.value = ''
    notice.value = ''
    detailTab.value = 'result'
    try {
      const data = await request(
        `/score-audits/${encodeURIComponent(key)}?account_id=${encodeURIComponent(id)}`,
        'GET',
        undefined,
        local.signal,
      )
      if (version !== detailGeneration || id !== props.accountId) return
      selected.value = data
      review.reviewed = data.audit.review_state === 'checked'
    } catch (e) {
      if (!local.signal.aborted) error.value = (e as Error).message
    } finally {
      if (version === detailGeneration) detailLoading.value = false
    }
  }
  async function saveReview() {
    if (!audit.value) return
    const record = audit.value
    const submitted = { ...review }
    const id = props.accountId,
      key = audit.value.source_key
    saving.value = true
    error.value = ''
    notice.value = ''
    try {
      const result = await request(
        `/score-audits/${encodeURIComponent(key)}/review`,
        'PUT',
        {
          account_id: id,
          ...submitted,
        },
      )
      if (id !== props.accountId) return
      Object.assign(record, {
        review_state: result.review_state,
        reviewed_at: result.reviewed_at,
      })
      notice.value = submitted.reviewed
        ? '已标记人工核查，AI评分保持原记录。'
        : '已恢复为未核查。'
      await loadRows()
    } catch (e) {
      if (id === props.accountId) error.value = (e as Error).message
    } finally {
      saving.value = false
    }
  }
  async function savePrompt() {
    const id = props.accountId
    saving.value = true
    error.value = ''
    notice.value = ''
    try {
      await request('/ai/prompts', 'POST', {
        account_id: id,
        title: promptTitle.value,
        content: promptContent.value,
      })
      if (id !== props.accountId) return
      promptDrafts.delete(id)
      await loadPrompts(true)
      notice.value =
        '新版本已启用。正在执行的任务继续使用原快照，下次开启评分使用新版本。'
      onChanged()
    } catch (e) {
      if (id === props.accountId) error.value = (e as Error).message
    } finally {
      saving.value = false
    }
  }
  async function activate(version: any) {
    const id = props.accountId
    saving.value = true
    error.value = ''
    notice.value = ''
    try {
      await request(`/ai/prompts/${version.id}/activate`, 'POST', {
        account_id: id,
      })
      if (id !== props.accountId) return
      await loadPrompts(false)
      notice.value = `已启用“${version.title}”，下次评分任务生效。`
      onChanged()
    } catch (e) {
      if (id === props.accountId) error.value = (e as Error).message
    } finally {
      saving.value = false
    }
  }
  async function editFromAudit() {
    promptContent.value = call.value.prompt_content
    promptTitle.value = `${call.value.prompt_name} · 校准`.slice(0, 120)
    selected.value = null
    tab.value = 'prompts'
    await nextTick()
    document.getElementById('audit-prompt-content')?.focus()
  }
  watch(
    () => [props.accountId, props.active, props.initialKey] as const,
    async ([id, active, key], previous) => {
      if (previous?.[0] && previous[0] !== id) {
        if (promptData.value)
          promptDrafts.set(previous[0], {
            title: promptTitle.value,
            content: promptContent.value,
          })
        selected.value = null
        rows.value = []
        promptData.value = null
        listController?.abort()
        detailController?.abort()
        generation++
        detailGeneration++
        detailLoading.value = false
        page.value = 1
        query.value = ''
        outcome.value = ''
        reviewState.value = ''
        error.value = ''
        notice.value = ''
      }
      if (!id || !active) {
        selected.value = null
        listController?.abort()
        detailController?.abort()
        generation++
        detailGeneration++
        promptGeneration++
        loading.value = false
        detailLoading.value = false
        return
      }
      const reset = loadedAccount !== id || !promptData.value
      loadedAccount = id
      await Promise.all([
        loadRows(),
        loadPrompts(reset).catch((e) => {
          if (id === props.accountId) error.value = e.message
        }),
      ])
      if (id === props.accountId && key) await open(key)
    },
    { immediate: true },
  )
  onUnmounted(() => {
    listController?.abort()
    detailController?.abort()
  })
  function applyFilter() {
    page.value = 1
    void loadRows()
  }
  function changePage(delta: number) {
    page.value += delta
    void loadRows()
  }
  function closeDetail() {
    selected.value = null
  }
  function loadDefaultPrompt() {
    promptContent.value = promptData.value.default.content
    promptTitle.value = '恢复默认评分规则'
  }
  function editVersion(version: any) {
    promptContent.value = version.content
    promptTitle.value = `${version.title} · 校准`.slice(0, 120)
  }

  function contribution(name: string) {
    const point = audit.value?.result_json?.dimension_scores?.find(
      (p: any) => p.name === name,
    )
    return point?.applicable && typeof point.earned === 'number'
      ? point.earned.toFixed(1) + ' / ' + point.weight + ' 分'
      : '不计入总分'
  }
  return {
    tab,
    detailTab,
    loading,
    saving,
    detailLoading,
    error,
    notice,
    rows,
    total,
    page,
    query,
    outcome,
    reviewState,
    selected,
    promptData,
    promptTitle,
    promptContent,
    review,
    statusLabels,
    reviewLabels,
    audit,
    call,
    assessment,
    profile,
    pretty,
    shortHash,
    loadRows,
    open,
    saveReview,
    savePrompt,
    activate,
    editFromAudit,
    applyFilter,
    contribution,
    changePage,
    closeDetail,
    loadDefaultPrompt,
    editVersion,
  }
}
