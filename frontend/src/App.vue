<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, ref, watch } from 'vue'
import {
  ArrowRightOutlined,
  CheckCircleOutlined,
  ClockCircleOutlined,
  CloseOutlined,
  DatabaseOutlined,
  FileTextOutlined,
  LinkOutlined,
  MenuOutlined,
  PauseCircleOutlined,
  PlayCircleOutlined,
  PlusOutlined,
  ReloadOutlined,
  RobotOutlined,
  SearchOutlined,
  SettingOutlined,
  StopOutlined,
  ThunderboltOutlined,
} from '@ant-design/icons-vue'
import SideNav from './components/SideNav.vue'
import AccountEditor from './components/AccountEditor.vue'
import AccountSummary from './components/AccountSummary.vue'
import EditorDrawer from './components/EditorDrawer.vue'
import ResumeEditor from './components/ResumeEditor.vue'
import ResumeLibrary from './components/ResumeLibrary.vue'
import SettingsOverview from './components/SettingsOverview.vue'
import DesktopSettings from './components/DesktopSettings.vue'
import AiFields from './components/AiFields.vue'
import RulesFields from './components/RulesFields.vue'
import JobsTable from './components/JobsTable.vue'
import CoreSkillCoverage from './components/CoreSkillCoverage.vue'
import TasksTable from './components/TasksTable.vue'
import JobSearchGuidance from './components/JobSearchGuidance.vue'
import { useWorkspace } from './composables/useWorkspace'
import {
  blacklistLabels,
  clone,
  cityName,
  dimensionLabels,
  jobStatus,
  stateLabels,
  type Page,
  type Account,
  type Resume,
} from './types'
import { utcTime } from './api'
import { fieldMessage } from './validation'
const ScoreAuditPage = defineAsyncComponent(() => import('./components/ScoreAuditPage.vue'))
const DeliveryPage = defineAsyncComponent(() => import('./components/DeliveryPage.vue'))

const {
  page,
  connected,
  accountId,
  accounts,
  jobs,
  tasks,
  resumes,
  blacklist,
  stats,
  taskEvents,
  selectedJob,
  selectedTask,
  collectionPreview,
  clearConfirmation,
  previewCollectionData,
  cancelClearCollection,
  clearCollectionData,
  error,
  notice,
  busy,
  loginState,
  loginError,
  keyConfigured,
  desktop,
  ai,
  rules,
  savedAi,
  savedRules,
  resumeTitle,
  resumeContent,
  resumeTechnicalSkills,
  resumeSkillPractices,
  black,
  draft,
  selectedAccount,
  accountDirty,
  activeTask,
  continueTask,
  focusTaskBrowser,
  effectiveAi,
  effectiveRules,
  run,
  refresh,
  editAccount: prepareAccount,
  saveAccount,
  openBrowser,
  checkLogin,
  closeBrowser,
  start,
  stop,
  showEvents,
  showEventJob,
  saveAi,
  saveRules,
  saveResume,
  importResume,
  cancelResumeImport,
  saveBlacklist,
  removeBlacklist,
} = useWorkspace()
const mobileNav = ref(false),
  settingsTab = ref<'model' | 'rules'>('model'),
  jobSearch = ref(''),
  filter = ref('all'),
  jobPage = ref(1)
const auditInitialKey = ref('')
const auditVisited = ref(false)
type Editor = 'account' | 'resume' | 'model' | 'rules'
const editor = ref<Editor | null>(null)
const editorSnapshot = ref('')
const resumeEditing = ref(false)
const editorTitles = computed(() => ({
  account: draft.value.id ? '修改 Boss 账户' : '新增 Boss 账户',
  resume: resumeEditing.value ? '修改简历并保存新版本' : '新增简历',
  model: '修改全局 AI 配置',
  rules: '修改全局评分规则',
}))
const editorForms = { account: 'account-config-form', resume: 'resume-editor-form', model: 'ai-connection-form', rules: 'scoring-rules-form' }
const editorLabels = { account: '保存账户配置', resume: '保存并启用简历', model: '保存 AI 配置', rules: '保存评分规则' }
function editorValue() {
  return JSON.stringify(editor.value === 'account' ? draft.value : editor.value === 'resume' ? [resumeTitle.value, resumeContent.value, resumeTechnicalSkills.value, resumeSkillPractices.value] : editor.value === 'model' ? ai.value : rules.value)
}
const editorDirty = computed(() => !!editor.value && editorValue() !== editorSnapshot.value)
function showEditor(value: Editor) {
  error.value = ''; notice.value = ''; fieldMessage.value = ''
  editor.value = value
  editorSnapshot.value = editorValue()
}
async function editAccount(account?: Account) {
  if (busy.value) return
  prepareAccount(account)
  await nextTick()
  showEditor('account')
}
function editResume(resume?: Resume) {
  resumeEditing.value = !!resume
  resumeTitle.value = resume?.title ?? '我的简历'
  resumeContent.value = resume?.content ?? ''
  resumeTechnicalSkills.value = resume?.technical_skills ?? ''
  resumeSkillPractices.value = resume?.skill_practices ?? ''
  showEditor('resume')
}
function editSettings() {
  ai.value = clone(savedAi.value)
  rules.value = clone(savedRules.value)
  showEditor(settingsTab.value)
}
function closeEditor() {
  const closing = editor.value
  editor.value = null
  cancelResumeImport()
  fieldMessage.value = ''; error.value = ''; notice.value = ''
  if (closing === 'account') prepareAccount(selectedAccount.value)
  ai.value = clone(savedAi.value)
  rules.value = clone(savedRules.value)
}
function submitEditor() {
  const kind = editor.value
  if (!kind) return
  const actions = { account: saveAccount, resume: saveResume, model: saveAi, rules: saveRules }
  const messages = { account: '账户配置已保存', resume: '简历已保存并启用，新内容将创建新版本', model: '全局 AI 配置已保存', rules: '全局评分规则已保存' }
  void run(async () => { await actions[kind](); closeEditor() }, messages[kind])
}
watch(page, value => { if(value === 'audit') auditVisited.value = true })
watch(accountId, () => { auditInitialKey.value = '' })
function auditScore(key: string) {
  selectedJob.value = null; selectedTask.value = null
  auditInitialKey.value = key; page.value = 'audit'
}
const titles: Record<Page, string> = {
  workbench: '求职工作台',
  jobs: '职位与评分',
  account: 'Boss 账户配置',
  resume: '我的简历',
  ai: 'AI 与评分规则',
  blacklist: '账户黑名单',
  audit: '评分审计',
  delivery: '职位投递',
}
const subtitles: Record<Page, string> = {
  workbench: '先筛选匹配岗位，再建立初步联系，面试由你推进。',
  jobs: '把时间留给更合适的机会，查看每个分数背后的理由。',
  account: '管理登录账户，为不同求职方向保存独立配置。',
  resume: '你的经历是匹配的起点，更新简历后将重新评估职位。',
  ai: '配置模型与匹配策略，找到能力和岗位之间的连接。',
  blacklist: '主动排除不合适的公司、职位和招聘者。',
  audit: '逐条核对评分依据，标记人工核查，按版本调整提示词。',
  delivery: '一键联系达标岗位，记录每次发送结果，后续沟通由你接手。',
}
const today = new Intl.DateTimeFormat('zh-CN', {
  month: 'long',
  day: 'numeric',
  weekday: 'long',
  timeZone: 'Asia/Shanghai',
}).format(new Date())
const candidates = computed(() => jobs.value.filter((v) => v.eligible_preview))
const sortedJobs = computed(() =>
  jobs.value
    .filter(
      (v) =>
        `${v.job.title} ${v.job.company}`
          .toLowerCase()
          .includes(jobSearch.value.toLowerCase()) &&
        (filter.value === 'all' ||
          (filter.value === 'eligible' && v.eligible_preview) ||
          (filter.value === 'pending' &&
            !v.matching &&
            !v.salary_filter?.reason) ||
          (filter.value === 'salary' && !!v.salary_filter?.reason) ||
          (filter.value === 'expired' && v.matching && !v.current)),
    )
    .sort((a, b) => (b.matching?.score ?? -1) - (a.matching?.score ?? -1)),
)
const totalPages = computed(() =>
  Math.max(1, Math.ceil(sortedJobs.value.length / 20)),
)
const pagedJobs = computed(() =>
  sortedJobs.value.slice((jobPage.value - 1) * 20, jobPage.value * 20),
)
const recommended = computed(() =>
  [...jobs.value]
    .sort((a, b) => (b.matching?.score ?? -1) - (a.matching?.score ?? -1))
    .slice(0, 4),
)
const effectiveAiReady = computed(() => {
  const accountAi = selectedAccount.value?.config.ai_override
  return !!effectiveAi.value.model && (accountAi ? !!accountAi.has_api_key : keyConfigured.value)
})
const configuredCount = computed(
  () =>
    Number(!!selectedAccount.value) +
    Number(!!resumes.value.length) +
    Number(effectiveAiReady.value),
)
watch([jobSearch, filter, accountId], () => {
  jobPage.value = 1
})
watch(totalPages, (total) => {
  if (jobPage.value > total) jobPage.value = total
})
function navigate(value: Page) {
  if (value === 'audit') auditInitialKey.value = ''
  page.value = value
  mobileNav.value = false
  void nextTick(() => document.getElementById('page-heading')?.focus())
}
function closeTaskEvents() {
  selectedTask.value = null
  taskEvents.value = []
}
function points(name: string) {
  const d = selectedJob.value?.matching?.result.dimension_scores?.find(
    (v: any) => v.name === name,
  )
  return d?.applicable
    ? `${d.earned.toFixed(1)} / ${d.weight} 分`
    : '不计入总分'
}
function eventLabel(kind: string) {
  return (
    (
      {
        viewed: '读取职位',
        scored: '完成评分',
        score_reused: '复用有效评分',
        score_queued: '进入评分队列',
        resume_profile_started: '准备简历资料',
        resume_profile_created: '简历资料提取完成',
        resume_profile_reused: '复用简历资料',
        resume_profile_retry: '重试简历资料提取',
        profile_keywords_filtered: '简历关键词已校验整理',
        profile_validation_failed: '简历资料校验未通过',
        resume_cache_skipped: '旧简历资料需重新提取',
        score_batch_usage: '评分批次用量',
        score_batch_size_adjusted: '调整明细批量大小',
        score_batch_split: '响应截断，拆批重试',
        blacklisted: '命中黑名单',
        salary_filtered: '月薪过滤',
        salary_search_prepared: '搜索薪资已准备',
        search_empty: '当前搜索无职位',
        collection_failed: '采集失败',
        score_failed: '评分失败',
        task_error: '任务提示',
        delivery_started: '准备首次投递',
        delivery_result: '首次投递结果',
        delivery_skipped: '本次不投递',
        delivery_error: '投递步骤异常',
        delivery_recipient_mismatch: '发送前身份核对',
        delivery_greeting_prepared: '自定义问候已填写',
        verification_required: '等待人工处理',
        verification_pending: '页面尚未恢复',
        verification_resumed: '继续采集',
        closed: '职位关闭',
      } as Record<string, string>
    )[kind] || kind
  )
}
function eventDescription(e: any) {
  if (e.kind === 'score_failed' && e.detail?.will_retry) return `${e.detail.error}；本次尝试已保留，将在更小批次重试。`
  return (
    e.detail?.error ||
    e.detail?.reason ||
    e.detail?.message ||
    (e.detail?.score !== undefined
      ? `匹配得分 ${e.detail.score} 分`
      : e.kind === 'viewed'
        ? e.detail?.new
          ? '发现新职位并保存至数据库'
          : '已更新职位，重复内容不会创建新快照'
        : e.kind === 'score_reused'
          ? '评分仍在有效期内，跳过重复调用 AI'
          : e.kind === 'closed'
            ? '职位已停止招聘'
            : '已记录处理结果')
  )
}
function eventJobUrl(event: any) {
  const raw = event.job_url || event.detail?.url
  if (typeof raw !== 'string') return ''
  try {
    const url = new URL(raw)
    return url.origin === 'https://www.zhipin.com' && /^\/job_detail\/[A-Za-z0-9_~-]+\.html$/.test(url.pathname)
      ? `${url.origin}${url.pathname}` : ''
  } catch { return '' }
}
</script>

<template>
  <a-config-provider
    :theme="{
      token: {
        colorPrimary: '#2563eb',
        borderRadius: 12,
        fontFamily:
          'Inter, -apple-system, BlinkMacSystemFont, Segoe UI, PingFang SC, sans-serif',
      },
    }"
  >
    <div class="app-shell" :class="`page-${page}`">
      <a class="skip-link" href="#main-content">跳到主要内容</a>
      <aside class="sidebar">
        <SideNav :current="page" @navigate="navigate" />
      </aside>
      <div class="main-shell">
        <header class="topbar">
          <div class="breadcrumb">
            <button
              type="button"
              class="icon-button mobile-menu"
              aria-label="打开导航"
              :aria-expanded="mobileNav"
              @click="mobileNav = true"
            >
              <MenuOutlined aria-hidden="true" /></button
            ><span>个人空间</span><span class="breadcrumb-divider">/</span
            ><strong>{{ titles[page] }}</strong>
          </div>
          <div class="topbar-tools">
            <span class="connection-state"
              ><span
                class="status-dot"
                :class="connected ? 'green' : 'amber'"
              ></span
              >{{ connected ? '服务已连接' : '正在连接' }}</span
            >
            <div class="account-picker">
              <span class="account-avatar" aria-hidden="true">{{
                selectedAccount?.name.slice(0, 1) || '我'
              }}</span><label class="visually-hidden" for="current-account"
                >当前账户</label
              ><select
                id="current-account"
                v-model="accountId"
                name="current_account"
              >
                <option disabled value="">请选择账户</option>
                <option v-for="a in accounts" :key="a.id" :value="a.id">
                  {{ a.name }}
                </option>
              </select>
            </div>
            <button
              type="button"
              class="icon-button header-add"
              aria-label="添加账户"
              title="添加账户"
              :disabled="busy" @click="editAccount()"
            >
              <PlusOutlined aria-hidden="true" />
            </button>
          </div>
        </header>
        <main id="main-content" class="content">
          <div class="page-heading">
            <div class="page-heading-copy">
              <span class="page-glyph" :class="page" aria-hidden="true">
                <RobotOutlined v-if="page === 'ai'" />
                <SettingOutlined v-else-if="page === 'account'" />
                <FileTextOutlined v-else-if="page === 'resume'" />
                <StopOutlined v-else-if="page === 'blacklist'" />
                <SearchOutlined v-else />
              </span>
              <div class="eyebrow">
                {{
                  page === 'workbench'
                    ? 'YOUR NEXT OPPORTUNITY'
                    : 'GET JOBS WORKSPACE'
                }}
              </div>
              <h1 id="page-heading" tabindex="-1">{{ titles[page] }}</h1>
              <p>{{ subtitles[page] }}</p>
            </div>
            <div class="heading-actions">
              <span v-if="page === 'workbench'" class="today-date">{{
                today
              }}</span><button
                v-if="page === 'account'"
                type="button"
                class="button secondary"
                :disabled="busy" @click="editAccount()"
              >
                <PlusOutlined aria-hidden="true" />添加账户
              </button>
              <button
                v-if="page === 'account'"
                type="button"
                class="button secondary"
                :disabled="busy || !selectedAccount"
                @click="
                  run(openBrowser, '')
                "
              >
                <LinkOutlined aria-hidden="true" />扫码登录
              </button>
              <button v-if="page === 'resume'" type="button" class="button primary" :disabled="busy || !accountId" @click="editResume()"><PlusOutlined aria-hidden="true" />新增简历</button>
              <button
                v-if="page !== 'account' && page !== 'ai'"
                type="button"
                class="button secondary"
                :disabled="busy || !accountId"
                @click="run(refresh, '数据已更新')"
              >
                <ReloadOutlined :spin="busy" aria-hidden="true" />刷新数据
              </button>
            </div>
          </div>
          <div
            v-if="page === 'account' || page === 'jobs'"
            class="platform-switch"
            aria-label="Boss 工作区页面"
          >
            <button
              type="button"
              :class="{ active: page === 'account' }"
              :aria-pressed="page === 'account'"
              @click="navigate('account')"
            >
              <SettingOutlined aria-hidden="true" />平台配置
            </button>
            <button
              type="button"
              :class="{ active: page === 'jobs' }"
              :aria-pressed="page === 'jobs'"
              @click="navigate('jobs')"
            >
              <SearchOutlined aria-hidden="true" />职位与评分
            </button>
          </div>
          <div v-if="!editor" class="announcements" aria-live="polite">
            <div v-if="activeTask?.state === 'waiting_verification' && page !== 'workbench'" class="feedback verification-callout" role="status">
              <span>职位采集已暂停，等待你在账户窗口处理安全校验。</span>
              <button type="button" class="text-button" @click="navigate('workbench')">前往处理</button>
            </div>
            <div
              v-if="error"
              id="error-summary"
              role="alert"
              tabindex="-1"
              class="feedback error-feedback"
            >
              <StopOutlined aria-hidden="true" /><span>{{ error }}</span
              ><button
                type="button"
                class="icon-button"
                aria-label="关闭错误提示"
                @click="error = ''"
              >
                <CloseOutlined aria-hidden="true" />
              </button>
            </div>
            <div
              v-else-if="fieldMessage"
              id="field-validation-feedback"
              class="feedback error-feedback"
              role="status"
            >
              <StopOutlined aria-hidden="true" /><span>{{ fieldMessage }}</span>
            </div>
            <div
              v-else-if="notice"
              class="feedback success-feedback"
              role="status"
            >
              <CheckCircleOutlined aria-hidden="true" /><span>{{ notice }}</span
              ><button
                type="button"
                class="icon-button"
                aria-label="关闭操作提示"
                @click="notice = ''"
              >
                <CloseOutlined aria-hidden="true" />
              </button>
            </div>
          </div>

          <DeliveryPage v-if="page === 'delivery'" :account-id="accountId" :active-task="activeTask" :busy="busy" @start="run(() => start('deliver'), '首次投递已启动，关闭管理页面不会停止任务')" @stop="run(stop, '已请求停止，正在保存发送结果')" @updated="run(refresh, '')" @job="(id, matchId) => run(() => showEventJob({job_id:id, detail:{match_id:matchId}}), '')" />
          <template v-if="page === 'workbench'">
            <section class="metrics metrics-totals" aria-label="累计概况">
              <article class="metric-card" aria-labelledby="total-jobs-title">
                <div class="metric-top">
                  <h2 id="total-jobs-title">累计入库职位</h2>
                  <span class="metric-icon teal"><DatabaseOutlined aria-hidden="true" /></span>
                </div>
                <strong>{{ stats.totals?.jobs ?? '—' }}</strong>
                <p class="metric-caption">当前账户 · 含已关闭职位，清除职位数据后重计</p>
              </article>
              <article class="metric-card" aria-labelledby="total-delivery-title">
                <div class="metric-top">
                  <h2 id="total-delivery-title">累计投递成功</h2>
                  <span class="metric-icon green"><CheckCircleOutlined aria-hidden="true" /></span>
                </div>
                <strong class="accent-number">{{ stats.totals?.delivery_sent ?? '—' }}</strong>
                <p class="metric-caption">{{ stats.delivery_enabled === false ? '投递账本尚未准备，暂无法统计' : '已确认发送次数（含人工核验），待核验不计入' }}</p>
              </article>
            </section>
            <section class="metrics" aria-label="今日概况">
              <div class="metric-card">
                <div class="metric-top">
                  <span>今日浏览职位</span
                  ><span class="metric-icon blue"
                    ><SearchOutlined aria-hidden="true"
                  /></span>
                </div>
                <strong>{{ stats.events?.viewed ?? 0 }}</strong><span
                  class="metric-caption"
                  >按职位去重统计</span
                >
              </div>
              <div class="metric-card">
                <div class="metric-top">
                  <span>今日新增职位</span
                  ><span class="metric-icon teal"
                    ><DatabaseOutlined aria-hidden="true"
                  /></span>
                </div>
                <strong>{{ stats.new_jobs ?? 0 }}</strong><span
                  class="metric-caption"
                  >新机会已保存至职位库</span
                >
              </div>
              <div class="metric-card">
                <div class="metric-top">
                  <span>今日完成评分</span
                  ><span class="metric-icon purple"
                    ><ThunderboltOutlined aria-hidden="true"
                  /></span>
                </div>
                <strong>{{ stats.events?.scored ?? 0 }}</strong><span
                  class="metric-caption"
                  >基于当前账户的简历</span
                >
              </div>
              <div class="metric-card">
                <div class="metric-top">
                  <span>有效高匹配职位</span
                  ><span class="metric-icon green"
                    ><CheckCircleOutlined aria-hidden="true"
                  /></span>
                </div>
                <strong class="accent-number">{{
                  candidates.length
                }}</strong><span class="metric-caption"
                  >已达到你的匹配门槛</span
                >
              </div>
            </section>
            <div class="dashboard-grid">
              <section
                class="panel execution-panel"
                aria-labelledby="execution-title"
              >
                <div class="panel-heading">
                  <div>
                    <h2 id="execution-title">先筛选，再建立联系</h2>
                    <p>每个阶段独立执行，每次开启处理一轮任务。</p>
                  </div>
                  <span class="pill" :class="activeTask ? 'blue' : 'muted'"
                    ><span
                      class="status-dot"
                      :class="activeTask ? 'blue' : 'muted'"
                    ></span
                    >{{ activeTask?.state === 'waiting_verification' ? '等待人工处理' : activeTask ? '任务运行中' : '等待开启' }}</span
                  >
                </div>
                <div v-if="activeTask?.state === 'waiting_verification'" class="verification-callout" role="status" aria-live="polite">
                  <strong>Boss 要求安全校验，职位采集已暂停</strong>
                  <p>{{ activeTask.details?.verification?.message }}</p>
                  <p v-if="activeTask.details?.verification?.keyword">搜索条件：{{ activeTask.details.verification.keyword }} · {{ cityName(activeTask.details.verification.city_code) }}</p>
                  <p v-else-if="activeTask.details?.verification?.expected_path">目标页面：{{ activeTask.details.verification.expected_path }}</p>
                  <p v-if="activeTask.details?.verification?.last_error" class="verification-error">{{ activeTask.details.verification.last_error }}</p>
                  <p class="field-hint">程序等待期间不会刷新或搜索。最多等待 5 分钟，并受本轮总时长限制；已入库职位和本轮计数保留。</p>
                  <div class="verification-actions">
                    <button type="button" class="button secondary" :disabled="busy" @click="run(focusTaskBrowser, '已显示当前账户窗口')">显示账户窗口</button>
                    <button type="button" class="button primary" :disabled="busy" @click="run(continueTask, '目标页面检查通过，采集已继续')">检查并继续</button>
                    <button type="button" class="button danger" :disabled="busy" @click="run(stop, '已请求停止当前任务')">停止任务</button>
                  </div>
                </div>
                <div class="workflow">
                  <div class="workflow-step">
                    <span class="step-icon blue"
                      ><SearchOutlined aria-hidden="true" /></span
                    ><span class="step-number">STEP 01</span>
                    <h3>采集有效职位</h3>
                    <p>
                      按城市与关键词浏览 Boss<br />自动去重，保存完整职位描述
                    </p>
                  </div>
                  <ArrowRightOutlined
                    class="workflow-arrow"
                    aria-hidden="true"
                  />
                  <div class="workflow-step">
                    <span class="step-icon purple"
                      ><RobotOutlined aria-hidden="true" /></span
                    ><span class="step-number">STEP 02</span>
                    <h3>匹配简历评分</h3>
                    <p>批量分析已入库职位<br />保留评分理由与问候草稿</p>
                  </div>
                  <ArrowRightOutlined
                    class="workflow-arrow"
                    aria-hidden="true"
                  />
                  <div class="workflow-step">
                    <span class="step-icon green"
                      ><LinkOutlined aria-hidden="true" /></span
                    ><span class="step-number">STEP 03</span>
                    <h3>高匹配首次投递</h3>
                    <p>
                      只联系达到要求的职位<br />保留问候与发送记录
                    </p>
                  </div>
                </div>
                <p v-if="selectedAccount" class="note collection-budget">
                  已保存的单轮上限：<strong>{{ selectedAccount.config.max_jobs }} 个职位</strong>。
                  <template v-if="activeTask?.kind === 'collect'">当前任务上限：<strong>{{ activeTask.details?.snapshot?.boss_config?.max_jobs ?? '未知' }} 个</strong>。</template>
                  达到上限即结束，包含已过滤或失败的职位；职位库保留历轮累计记录。
                </p>
                <p v-if="accountDirty" role="status" class="note">账户配置有未保存的修改，请回到账户配置保存后再开启任务。</p>
                <div class="execution-actions">
                  <button
                    type="button"
                    class="button primary"
                    :disabled="busy || !accountId || !!activeTask"
                    @click="run(() => start('collect'), '职位采集已启动')"
                  >
                    <PlayCircleOutlined
                      aria-hidden="true"
                    />开启职位采集</button
                  ><button
                    type="button"
                    class="button secondary"
                    :disabled="busy || !accountId || !!activeTask"
                    @click="run(() => start('score'), '批量评分已启动')"
                  >
                    <ThunderboltOutlined
                      aria-hidden="true"
                    />开启批量评分</button
                  ><button
                    v-if="activeTask && activeTask.state !== 'waiting_verification'"
                    type="button"
                    class="button danger"
                    :disabled="busy"
                    @click="run(stop, '已请求停止当前任务')"
                  >
                    <PauseCircleOutlined aria-hidden="true" />停止任务</button
                  ><button
                    v-if="!activeTask"
                    type="button"
                    class="button secondary"
                    :disabled="busy || !accountId"
                    @click="navigate('delivery')"
                  >
                    前往职位投递
                  </button>
                </div>
                <div class="execution-footer">
                  <CheckCircleOutlined
                    aria-hidden="true"
                  />采集达到预算后结束；关闭页面不会停止任务，请点击“停止任务”。
                </div>
              </section>
              <section
                class="panel readiness-panel"
                aria-labelledby="readiness-title"
              >
                <div class="panel-heading">
                  <div>
                    <h2 id="readiness-title">开始前的准备</h2>
                    <p>当前账户 · {{ configuredCount }} / 3 项已配置</p>
                  </div>
                  <SettingOutlined aria-hidden="true" />
                </div>
                <div class="readiness-list">
                  <button
                    type="button"
                    @click="navigate('account')"
                  >
                    <span
                      class="readiness-icon"
                      :class="selectedAccount ? 'green' : 'muted'"
                      ><CheckCircleOutlined
                        v-if="selectedAccount"
                        aria-hidden="true" /><ClockCircleOutlined
                        v-else
                        aria-hidden="true" /></span
                    ><span
                      ><strong>Boss 账户与偏好</strong
                      ><small>{{
                        selectedAccount
                          ? `${cityName(selectedAccount.config.city_code)} · ${selectedAccount.config.keywords.join(' / ')}`
                          : '添加账户和搜索方向'
                      }}</small></span
                    ><ArrowRightOutlined aria-hidden="true" /></button
                  ><button type="button" @click="navigate('resume')">
                    <span
                      class="readiness-icon"
                      :class="resumes.length ? 'green' : 'muted'"
                      ><CheckCircleOutlined
                        v-if="resumes.length"
                        aria-hidden="true" /><ClockCircleOutlined
                        v-else
                        aria-hidden="true" /></span
                    ><span
                      ><strong>用于匹配的简历</strong
                      ><small>{{
                        resumes[0]?.title || '请保存一份简历文字'
                      }}</small></span
                    ><ArrowRightOutlined aria-hidden="true" /></button
                  ><button type="button" @click="navigate('ai')">
                    <span
                      class="readiness-icon"
                      :class="effectiveAiReady ? 'green' : 'muted'"
                      ><CheckCircleOutlined
                        v-if="effectiveAiReady"
                        aria-hidden="true" /><ClockCircleOutlined
                        v-else
                        aria-hidden="true" /></span
                    ><span
                      ><strong>AI 与评分策略</strong
                      ><small>{{
                        effectiveAiReady
                          ? `${effectiveAi.model} · 门槛 ${effectiveRules.threshold} 分`
                          : effectiveAi.model ? `${effectiveAi.model} · API Key 待配置` : '配置模型连接与匹配规则'
                      }}</small></span
                    ><ArrowRightOutlined aria-hidden="true" />
                  </button>
                </div>
                <div class="login-summary">
                  <span
                    class="pill"
                    :class="loginState === 'logged_in' ? 'green' : 'amber'"
                    >{{ stateLabels[loginState] }}</span><button
                    type="button"
                    class="text-button"
                    :disabled="busy || !accountId"
                    @click="run(checkLogin, '已更新登录状态')"
                  >
                    检查 Boss 登录
                  </button>
                </div>
              </section>
            </div>
            <JobSearchGuidance />
            <section class="panel section" aria-labelledby="recent-tasks-title">
              <div class="panel-heading">
                <div>
                  <h2 id="recent-tasks-title">最近任务</h2>
                  <p>查看采集与评分的处理进度和执行记录。</p>
                </div>
                <span class="subtle-count">{{ tasks.length }} 条任务</span>
              </div>
              <TasksTable
                :tasks="tasks"
                @events="
                  (task) => run(() => showEvents(task), '任务记录已加载')
                "
              />
            </section>
            <section class="panel section" aria-labelledby="recommended-title">
              <div class="panel-heading">
                <div>
                  <h2 id="recommended-title">值得关注的职位</h2>
                  <p>优先查看匹配度较高的机会，投递前还需审阅依据。</p>
                </div>
                <button
                  type="button"
                  class="text-button"
                  @click="navigate('jobs')"
                >
                  查看全部职位 <ArrowRightOutlined aria-hidden="true" />
                </button>
              </div>
              <JobsTable
                :items="recommended"
                label="值得关注的职位"
                @show="(v) => (selectedJob = v)"
              />
            </section>
          </template>

          <template v-if="page === 'account'">
            <section
              class="panel section account-list"
              aria-labelledby="account-list-title"
            >
              <div class="panel-heading">
                <div>
                  <h2 id="account-list-title">我的 Boss 账户</h2>
                  <p>每个账户使用独立登录窗口和浏览器数据。</p>
                </div>
                <span class="subtle-count">{{ accounts.length }} 个账户</span>
              </div>
              <div
                v-if="accounts.length"
                class="table-wrapper"
                tabindex="0"
                role="region"
                aria-label="Boss账户列表"
              >
                <table>
                  <caption class="visually-hidden">
                    账户及各自搜索偏好
                  </caption>
                  <thead>
                    <tr>
                      <th scope="col">账户名称</th>
                      <th scope="col">搜索偏好</th>
                      <th scope="col">AI / 规则</th>
                      <th scope="col">访问间隔</th>
                      <th scope="col">操作</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="a in accounts" :key="a.id">
                      <th scope="row">
                        <span class="task-name"
                          ><span class="account-avatar">{{
                            a.name.slice(0, 1)
                          }}</span
                          >{{ a.name
                          }}<span
                            v-if="a.id === accountId"
                            class="pill purple small-pill"
                            >当前</span
                          ></span
                        >
                      </th>
                      <td data-label="搜索偏好">
                        {{ cityName(a.config.city_code)
                        }}<span class="cell-secondary">{{
                          a.config.keywords.join(' / ')
                        }}</span>
                      </td>
                      <td data-label="AI / 规则">
                        <span class="cell-secondary"
                          >AI
                          {{
                            a.config.ai_override ? '独立配置' : '使用全局'
                          }}</span
                        ><span class="cell-secondary"
                          >评分
                          {{
                            a.config.rules_override ? '独立配置' : '使用全局'
                          }}</span
                        >
                      </td>
                      <td data-label="访问间隔">
                        {{ a.config.delay_min_seconds }}–{{
                          a.config.delay_max_seconds
                        }}
                        秒
                      </td>
                      <td data-label="操作">
                        <button
                          type="button"
                          class="text-button"
                          @click="editAccount(a)"
                        >
                          编辑配置</button
                        ><button
                          v-if="a.id !== accountId"
                          type="button"
                          class="text-button"
                          @click="accountId = a.id"
                        >
                          切换账户
                        </button>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <div v-else class="empty-state compact">
                <FileTextOutlined aria-hidden="true" /><strong
                  >添加你的第一个 Boss 账户</strong
                >
                <p>点击“添加账户”，填写并保存后即可打开浏览器扫码登录。</p>
              </div>
            </section>
            <div class="account-grid">
              <AccountSummary :account="selectedAccount" :busy="busy" @edit="editAccount(selectedAccount)" @create="editAccount()" />
              <aside class="account-help">
                <section class="panel">
                  <div class="panel-heading">
                    <div>
                      <h2>登录当前账户</h2>
                      <p>{{ selectedAccount?.name || '请先添加一个账户' }}</p>
                    </div>
                  </div>
                  <div class="panel-body login-card">
                    <span class="browser-illustration" aria-hidden="true"
                      ><span></span><span></span><span></span
                      ><i><LinkOutlined aria-hidden="true" /></i
                    ></span>
                    <p>
                      打开独立浏览器，在 Boss
                      页面手动扫码，状态每 3 秒自动更新。已有专属窗口会置前，登录信息保留在当前账户。
                    </p>
                    <button
                      type="button"
                      class="button primary"
                      :disabled="busy || !accountId"
                      @click="
                        run(openBrowser, '')
                      "
                    >
                      <LinkOutlined aria-hidden="true" />打开浏览器登录</button
                    ><button
                      type="button"
                      class="button secondary"
                      :disabled="busy || !accountId"
                      @click="run(checkLogin, '登录状态已更新')"
                    >
                      检查登录状态</button
                    ><button
                      type="button"
                      class="button secondary"
                      :disabled="busy || !accountId || !!activeTask || ['browser_closed', 'unchecked'].includes(loginState)"
                      @click="run(closeBrowser, '')"
                    >关闭账户窗口</button><span
                      class="pill"
                      role="status"
                      aria-live="polite"
                      :class="loginState === 'logged_in' ? 'green' : 'amber'"
                      >{{ stateLabels[loginState] }}</span
                    >
                    <p v-if="loginError" class="field-hint" role="alert">{{ loginError }}</p>
                    <p class="field-hint">登录后可关闭窗口，账户登录数据会保留。采集或投递时需保持窗口运行，单独评分无需打开浏览器。</p>
                  </div>
                </section>
                <div class="help-callout">
                  <CheckCircleOutlined aria-hidden="true" />
                  <div>
                    <strong>配置保存在当前账户</strong>
                    <p>
                      独立 AI
                      和评分规则可按需开启。修改配置后，下一轮任务将使用新设置。
                    </p>
                  </div>
                </div>
              </aside>
            </div>
          </template>

          <template v-if="page === 'jobs'">
            <section class="panel" aria-labelledby="jobs-list-title">
              <div class="panel-heading jobs-library-heading">
                <div>
                  <h2 id="jobs-list-title">
                    职位库 <span class="subtle-count">{{ jobs.length }}</span>
                  </h2>
                  <p>此处为历轮累计职位与评分问候；单轮限额不会清空历史。实际发送状态请到“职位投递”查看。</p>
                </div>
                <div class="jobs-library-actions">
                  <button type="button" class="button danger" :disabled="busy || !accountId || !!activeTask" @click="run(previewCollectionData, '')">清空当前账户采集数据</button>
                  <span class="pill purple">高匹配门槛 {{ effectiveRules.threshold }} 分</span>
                </div>
              </div>
              <search class="filter-toolbar" aria-label="筛选职位">
                <div class="search-field">
                  <SearchOutlined aria-hidden="true" /><label
                    class="visually-hidden"
                    for="job-search"
                    >搜索职位或公司</label
                  ><input
                    id="job-search"
                    v-model="jobSearch"
                    name="job_search"
                    type="search"
                    placeholder="搜索职位名称或公司"
                    autocomplete="off"
                  />
                </div>
                <div class="filter-control">
                  <label for="job-filter">匹配状态</label
                  ><select id="job-filter" v-model="filter" name="job_filter">
                    <option value="all">全部职位</option>
                    <option value="eligible">有效高匹配</option>
                    <option value="pending">等待评分</option>
                    <option value="salary">月薪不符 / 待确认</option>
                    <option value="expired">需要重评</option>
                  </select>
                </div>
                <span class="filter-count"
                  >找到 {{ sortedJobs.length }} 个职位</span
                >
              </search>
              <JobsTable :items="pagedJobs" @show="(v) => (selectedJob = v)" />
              <div class="pagination">
                <span>当前载入最近 {{ jobs.length }} 个职位，按匹配度排序</span>
                <div>
                  <button
                    type="button"
                    class="button secondary small"
                    :disabled="jobPage === 1"
                    @click="jobPage--"
                  >
                    上一页</button
                  ><span>{{ jobPage }} / {{ totalPages }}</span
                  ><button
                    type="button"
                    class="button secondary small"
                    :disabled="jobPage >= totalPages"
                    @click="jobPage++"
                  >
                    下一页
                  </button>
                </div>
              </div>
            </section>
          </template>

          <template v-if="page === 'resume'">
            <ResumeLibrary :resumes="resumes" :busy="busy" :has-account="!!accountId" :account-id="accountId" :active-task="activeTask" @create="editResume()" @edit="editResume" />
          </template>

          <template v-if="page === 'ai'">
            <div class="settings-nav" aria-label="配置页面">
              <button
                type="button"
                :class="{ active: settingsTab === 'model' }"
                :aria-pressed="settingsTab === 'model'"
                @click="settingsTab = 'model'"
              >
                <RobotOutlined aria-hidden="true" />模型连接</button
              ><button
                type="button"
                :class="{ active: settingsTab === 'rules' }"
                :aria-pressed="settingsTab === 'rules'"
                @click="settingsTab = 'rules'"
              >
                <SettingOutlined aria-hidden="true" />评分策略
              </button>
            </div>
            <div class="settings-grid">
              <div>
                <SettingsOverview :tab="settingsTab" :ai="savedAi" :account-ai="selectedAccount?.config.ai_override" :rules="savedRules" :key-configured="keyConfigured" :busy="busy" :desktop="desktop" @edit="editSettings" @edit-account-ai="editAccount(selectedAccount)" />
                <DesktopSettings v-if="settingsTab === 'model' && desktop" />
              </div>
              <aside class="settings-help">
                <div class="help-callout">
                  <RobotOutlined aria-hidden="true" />
                  <div>
                    <strong>{{
                      settingsTab === 'model'
                        ? '一次匹配多个职位'
                        : '让评分有迹可循'
                    }}</strong>
                    <p>
                      {{
                        settingsTab === 'model'
                          ? '模型会结合当前账户的简历，批量分析已入库的职位，并生成可审阅的匹配理由。'
                          : '每项得分都关联职位要求与简历原文。信息不足时标记待确认，不把未知内容当作符合。'
                      }}
                    </p>
                  </div>
                </div>
                <section class="panel small-info-panel">
                  <h3>当前生效范围</h3>
                  <p>{{ selectedAccount?.name || '尚未选择账户' }}</p>
                  <dl>
                    <dt>AI 连接</dt>
                    <dd>
                      {{
                        selectedAccount?.config.ai_override
                          ? '使用账户独立配置'
                          : '继承全局配置'
                      }}
                    </dd>
                    <dt>评分规则</dt>
                    <dd>
                      {{
                        selectedAccount?.config.rules_override
                          ? '使用账户独立规则'
                          : '继承全局规则'
                      }}
                    </dd>
                  </dl>
                  <button
                    type="button"
                    class="text-button"
                    @click="
                      selectedAccount
                        ? editAccount(selectedAccount)
                        : editAccount()
                    "
                  >
                    调整账户配置 <ArrowRightOutlined aria-hidden="true" />
                  </button>
                </section>
                <p class="fine-print">
                  测试连接仅发送固定测试文字。正式评分会将简历和职位描述发送给所选模型服务。
                </p>
              </aside>
            </div>
          </template>

          <template v-if="page === 'blacklist'">
            <section class="panel">
              <form
                action="/api/blacklists"
                method="post"
                aria-labelledby="blacklist-form-title"
                @submit.prevent="run(saveBlacklist, '黑名单规则已添加')"
              >
                <div class="panel-heading">
                  <div>
                    <h2 id="blacklist-form-title">添加排除规则</h2>
                    <p>采集记录会保留，命中的职位将从评分和候选列表中排除。</p>
                  </div>
                  <span class="pill muted">仅当前账户</span>
                </div>
                <div class="blacklist-form panel-body">
                  <div class="field">
                    <label for="black-kind">匹配类型</label
                    ><select id="black-kind" v-model="black.kind" name="kind">
                      <option
                        v-for="(label, key) in blacklistLabels"
                        :key="key"
                        :value="key"
                      >
                        {{ label }}
                      </option>
                    </select>
                  </div>
                  <div class="field">
                    <label for="black-value"
                      >匹配内容 <span class="required">*</span></label
                    ><input
                      id="black-value"
                      v-model="black.value"
                      name="value"
                      required
                      maxlength="255"
                      placeholder="填写公司、职位或招聘者名称"
                    />
                  </div>
                  <div class="field">
                    <label for="black-reason">备注原因</label
                    ><input
                      id="black-reason"
                      v-model="black.reason"
                      name="reason"
                      maxlength="500"
                      placeholder="可选，记录排除原因"
                    />
                  </div>
                  <button
                    type="submit"
                    class="button primary"
                    :disabled="busy || !accountId"
                  >
                    <PlusOutlined aria-hidden="true" />添加规则
                  </button>
                </div>
              </form>
            </section>
            <section class="panel section">
              <div class="panel-heading">
                <div>
                  <h2>已保存的排除规则</h2>
                  <p>名称采用包含匹配，职位标识采用精确匹配。</p>
                </div>
                <span class="subtle-count">{{ blacklist.length }} 条规则</span>
              </div>
              <div
                v-if="blacklist.length"
                class="table-wrapper"
                tabindex="0"
                role="region"
                aria-label="黑名单规则列表"
              >
                <table>
                  <thead>
                    <tr>
                      <th scope="col">匹配内容</th>
                      <th scope="col">类型</th>
                      <th scope="col">备注</th>
                      <th scope="col">操作</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="b in blacklist" :key="b.id">
                      <th scope="row">{{ b.value }}</th>
                      <td data-label="类型">
                        <span class="pill muted">{{
                          blacklistLabels[b.kind]
                        }}</span>
                      </td>
                      <td data-label="备注">{{ b.reason || '—' }}</td>
                      <td data-label="操作">
                        <button
                          type="button"
                          class="text-button danger-text"
                          @click="
                            run(() => removeBlacklist(b.id), '黑名单规则已移除')
                          "
                        >
                          移除
                        </button>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <div v-else class="empty-state">
                <StopOutlined aria-hidden="true" /><strong
                  >还没有排除规则</strong
                >
                <p>添加不合适的公司或职位，让后续匹配更专注。</p>
              </div>
            </section>
          </template>
          <ScoreAuditPage v-if="auditVisited" v-show="page === 'audit'" :active="page === 'audit'" :account-id="accountId" :initial-key="auditInitialKey" @changed="run(refresh, '')" />
          <footer class="page-footer">
            <span>Get Jobs · 个人求职工作台</span
            ><span>采集、评分与首次投递分别手动开启</span>
          </footer>
        </main>
      </div>
    </div>
    <EditorDrawer v-if="editor" :title="editorTitles[editor]" :form-id="editorForms[editor]" :submit-label="editorLabels[editor]" :busy="busy" :dirty="editorDirty" :error="error" :notice="notice" :field-message="fieldMessage" @close="closeEditor">
      <AccountEditor v-if="editor === 'account'" v-model="draft" :desktop="desktop" @save="submitEditor" />
      <ResumeEditor v-else-if="editor === 'resume'" v-model:title="resumeTitle" v-model:content="resumeContent" v-model:technical-skills="resumeTechnicalSkills" v-model:skill-practices="resumeSkillPractices" @save="submitEditor" @import="event => run(() => importResume(event), '')" />
      <form v-else-if="editor === 'model'" id="ai-connection-form" class="editor-form" action="/api/settings/ai" method="post" aria-label="全局 AI 连接表单" @submit.prevent="submitEditor">
        <p class="editor-intro">未开启账户独立配置时使用此连接。保存后，新任务使用新配置。</p>
        <AiFields v-model="ai" prefix="global-ai" :desktop="desktop" autofocus />
      </form>
      <form v-else id="scoring-rules-form" class="editor-form" action="/api/settings/rules" method="post" aria-label="全局评分规则表单" @submit.prevent="submitEditor">
        <p class="editor-intro">五项权重合计须为 100。保存后，新任务按更新后的策略评分。</p>
        <RulesFields v-model="rules" prefix="global-rules" autofocus />
      </form>
    </EditorDrawer>
    <a-modal
      :open="!!collectionPreview"
      title="清空当前账户采集数据"
      root-class-name="collection-clear-dialog"
      :footer="null"
      :closable="!busy"
      :mask-closable="false"
      :keyboard="!busy"
      @cancel="cancelClearCollection"
    >
      <template v-if="collectionPreview">
        <p>账户：<strong>{{ collectionPreview.account_name }}</strong></p>
        <p>将永久删除以下记录，并重置该账户的采集、评分任务历史与相关统计：</p>
        <ul>
          <li>职位 {{ collectionPreview.counts.jobs }} 条、职位快照 {{ collectionPreview.counts.snapshots }} 条</li>
          <li>评分历史与问候草稿 {{ collectionPreview.counts.matches }} 条</li>
          <li>逐职位审计 {{ collectionPreview.counts.score_audits ?? 0 }} 条、AI 交互快照 {{ collectionPreview.counts.ai_calls ?? 0 }} 条</li>
          <li>任务 {{ collectionPreview.counts.tasks }} 条、任务事件 {{ collectionPreview.counts.events }} 条</li>
        </ul>
        <p>保留账户与配置、提示词版本、简历和简历画像、黑名单、浏览器登录数据和投递账本；其他账户不受影响。清空后相同职位会重新入库、重新评分并产生 AI 用量，已投递记录和额度不会重置。</p>
        <p v-if="!collectionPreview.can_clear || activeTask" role="alert">请先停止当前账户任务，等待任务结束后再清空。</p>
        <p v-if="error" role="alert">{{ error }}</p>
        <div class="field">
          <label for="clear-collection-confirmation">输入“清空”确认</label>
          <input id="clear-collection-confirmation" v-model="clearConfirmation" autocomplete="off" :disabled="busy" />
        </div>
        <div class="collection-clear-actions">
          <button type="button" class="button secondary" :disabled="busy" @click="cancelClearCollection">取消</button>
          <button type="button" class="button danger" :disabled="busy || !collectionPreview.can_clear || !!activeTask || clearConfirmation !== '清空'" @click="run(clearCollectionData, '')">确认清空</button>
        </div>
      </template>
    </a-modal>
    <a-drawer
      :open="mobileNav"
      placement="left"
      :width="260"
      :closable="false"
      :body-style="{ padding: 0 }"
      root-class-name="mobile-nav-drawer"
      @close="mobileNav = false"
      ><SideNav
        :current="page"
        mobile
        @navigate="navigate"
        @close="mobileNav = false"
    /></a-drawer>
    <a-drawer
      :open="!!selectedJob"
      :z-index="1200"
      title="职位详情与匹配依据"
      :width="720"
      root-class-name="detail-drawer job-detail-drawer"
      @close="selectedJob = null"
    >
      <template v-if="selectedJob"
        ><p v-if="selectedJob.event_match" class="note">正在查看任务事件对应的评分记录。<template v-if="selectedJob.historical_job">以下职位内容为评分当时的原文快照。</template></p><div class="detail-job-heading">
          <span class="pill" :class="jobStatus(selectedJob).tone">{{
            jobStatus(selectedJob).label
          }}</span>
          <h2>{{ selectedJob.job.title }}</h2>
          <p>{{ selectedJob.job.company }} · {{ selectedJob.job.location }}</p>
          <div class="detail-job-meta">
            <strong class="salary">{{ selectedJob.job.salary }}</strong><a
              :href="selectedJob.job.url"
              target="_blank"
              rel="noopener noreferrer"
              >前往 Boss 查看 <ArrowRightOutlined aria-hidden="true"
            /></a>
          </div>
        </div>
        <div v-if="selectedJob.matching" class="detail-score-banner">
          <div>
            <span>简历匹配度</span
            ><strong
              >{{ selectedJob.matching.score }}<small> / 100</small></strong
            >
          </div>
          <div>
            <span
              class="pill"
              :class="selectedJob.current ? 'green' : 'amber'"
              >{{
                selectedJob.current ? '评分当前有效' : '历史结果，需重评'
              }}</span><small
              >有效至 {{ utcTime(selectedJob.matching.expires_at) }}</small
            >
          </div>
        </div>
        <button v-if="selectedJob.matching" class="button quiet" @click="auditScore(selectedJob.matching.result.audit_key || `match:${selectedJob.matching.id}`)">审计这次评分</button>
        <CoreSkillCoverage v-if="selectedJob.matching" :result="selectedJob.matching.result" />
        <section class="detail-section">
          <h3>职位描述</h3>
          <p v-if="selectedJob.salary_filter?.reason" class="note">
            {{ selectedJob.salary_filter.reason }}
          </p>
          <p class="preserve-lines">{{ selectedJob.job.description }}</p>
        </section>
        <template v-if="selectedJob.matching"
          ><section class="detail-section">
            <h3>匹配维度与依据</h3>
            <details
              v-for="d in selectedJob.matching.result.assessment.dimensions"
              :key="d.name"
              class="evidence-row"
            >
              <summary>
                <span>{{ dimensionLabels[d.name] }}</span><strong>{{
                  points(d.name)
                }}</strong>
              </summary>
              <p>{{ d.reason }}</p>
              <blockquote v-if="d.jd_evidence">
                <span>职位要求</span>{{ d.jd_evidence }}
              </blockquote>
              <blockquote v-if="d.resume_evidence">
                <span>简历依据</span>{{ d.resume_evidence }}
              </blockquote>
            </details>
          </section>
          <section class="detail-section">
            <h3>差距与待确认事项</h3>
            <ul
              v-if="selectedJob.matching.result.assessment.gaps.length"
              class="gap-list"
            >
              <li
                v-for="gap in selectedJob.matching.result.assessment.gaps"
                :key="gap"
              >
                {{ gap }}
              </li>
            </ul>
            <p v-else class="field-hint">本次评估未列出额外差距。</p>
            <div
              v-for="c in selectedJob.matching.result.assessment
                .hard_constraints"
              :key="c.name"
              class="constraint-row"
            >
              <span
                class="pill"
                :class="c.status === 'pass' ? 'green' : 'amber'"
                >{{
                  c.status === 'pass'
                    ? '符合'
                    : c.status === 'fail'
                      ? '不符合'
                      : '待确认'
                }}</span><strong>{{ c.name }}</strong>
              <p>{{ c.jd_evidence }}</p>
              <p v-if="c.resume_evidence" class="field-hint">
                简历依据：{{ c.resume_evidence }}
              </p>
            </div>
          </section>
          <section class="detail-section greeting-section">
            <div class="section-title">
              <h3>个性化问候草稿</h3>
              <span class="pill muted">评分生成 · 发送状态见投递记录</span>
            </div>
            <blockquote>
              {{ selectedJob.matching.result.assessment.greeting }}
            </blockquote>
            <p class="field-hint">
              首次联系草稿需核对岗位关联和真实经历。HR
              回复后请本人继续沟通，工具不代答或自动追聊。
            </p>
          </section>
          <p class="fine-print">
            评估时间
            {{
              utcTime(selectedJob.matching.evaluated_at)
            }}。此结果仅辅助判断，当前不会自动发送问候或简历。
          </p></template
        >
        <div v-else class="help-callout">
          <RobotOutlined aria-hidden="true" />
          <div>
            <strong>此职位尚未评分</strong>
            <p>保存简历并配置 AI 后，在工作台开启批量评分。</p>
          </div>
        </div></template
      >
    </a-drawer>
    <a-drawer
      :open="!!selectedTask"
      title="任务执行记录"
      :width="680"
      root-class-name="detail-drawer task-record-drawer"
      @close="closeTaskEvents"
      ><template v-if="selectedTask"
        ><div class="event-task-summary">
          <span class="pill purple">{{
            selectedTask.kind === 'collect' ? '职位采集' : selectedTask.kind === 'deliver' ? '首次投递' : '批量评分'
          }}</span><span>{{ utcTime(selectedTask.created_at) }}</span>
        </div>
        <p v-if="error" role="alert" class="note">{{ error }}</p>
        <p v-if="taskEvents.length >= 200" class="field-hint">当前展示最近 200 条事件。</p>
        <ol v-if="taskEvents.length" class="event-timeline">
          <li v-for="(e, i) in taskEvents" :key="e.id ?? i">
            <span
              class="timeline-dot"
              :class="
                e.kind.includes('failed') || e.kind === 'task_error'
                  ? 'red'
                  : 'purple'
              "
            ></span>
            <div class="event-heading">
              <strong>{{ eventLabel(e.kind) }}</strong><time>{{
                utcTime(e.created_at)
              }}</time>
            </div>
            <div v-if="e.job_id || eventJobUrl(e)" class="event-job-context">
              <a v-if="eventJobUrl(e)" :href="eventJobUrl(e)" target="_blank" rel="noopener noreferrer" class="event-job-title">{{ e.job_title || '打开对应 Boss 职位' }} <LinkOutlined aria-hidden="true" /></a>
              <strong v-else>{{ e.job_title || '关联职位记录已不存在' }}</strong>
              <span v-if="e.job_company">{{ e.job_company }}</span>
              <small v-if="e.platform_job_id">职位标识：{{ e.platform_job_id }}</small>
              <button v-if="e.job_id && e.job_title" type="button" class="button quiet" :disabled="busy" @click="run(() => showEventJob(e), '')">{{ e.detail?.match_id ? '查看本次评分' : '查看当前职位' }}</button>
            </div>
            <span v-else class="event-scope">{{ e.kind === 'score_batch_usage' ? '批次记录' : '任务级记录 · 不对应单个职位' }}</span>
            <p>{{ eventDescription(e) }}</p>
            <button v-if="e.kind === 'score_failed' || e.kind === 'scored'" class="button quiet" @click="auditScore(e.detail?.audit_key || (e.detail?.match_id ? `match:${e.detail.match_id}` : `event:${e.id}`))">审计评分记录</button>
          </li>
        </ol>
        <div v-else class="empty-state">
          <ClockCircleOutlined aria-hidden="true" /><strong
            >暂时没有执行记录</strong
          >
          <p>任务运行后会在这里记录进度。</p>
        </div></template
      ></a-drawer
    >
  </a-config-provider>
</template>
