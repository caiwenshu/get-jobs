import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  reactive,
  ref,
  watch,
} from 'vue'
import { bootstrap, request } from '../api'
import { readResumeFile } from '../resumeImport'
import {
  clone,
  newAi,
  newBoss,
  newRules,
  type Account,
  type AiConfig,
  type BossConfig,
  type Page,
  type Rules,
} from '../types'

export interface AccountDraft {
  id: string | null
  name: string
  config: BossConfig
  ownAi: boolean
  ownRules: boolean
  ai: AiConfig
  rules: Rules
}

export function useWorkspace() {
  const page = ref<Page>('workbench'),
    connected = ref(false),
    accountId = ref('')
  const accounts = ref<Account[]>([]),
    jobs = ref<any[]>([]),
    tasks = ref<any[]>([]),
    resumes = ref<any[]>([])
  const blacklist = ref<any[]>([]),
    stats = ref<any>({ events: {} }),
    taskEvents = ref<any[]>([])
  const selectedJob = ref<any>(null),
    selectedTask = ref<any>(null)
  const collectionPreview = ref<{
    account_id: string
    account_name: string
    can_clear: boolean
    counts: { jobs: number; snapshots: number; matches: number; tasks: number; events: number; ai_calls?: number; score_audits?: number }
  } | null>(null)
  const clearConfirmation = ref('')
  const error = ref(''),
    notice = ref(''),
    pending = ref(0),
    busy = computed(() => pending.value > 0)
  const loginState = ref('unchecked'),
    keyConfigured = ref(false)
  const desktop = ref(false)
  const loginError = ref('')
  const ai = ref(newAi()),
    rules = ref(newRules())
  const savedAi = ref(newAi()),
    savedRules = ref(newRules())
  const resumeTitle = ref('我的简历'),
    resumeContent = ref(''),
    resumeTechnicalSkills = ref(''),
    resumeSkillPractices = ref('')
  const black = reactive({ kind: 'company', value: '', reason: '' })
  const draft = ref<AccountDraft>({
    id: null,
    name: '',
    config: newBoss(),
    ownAi: false,
    ownRules: false,
    ai: newAi(),
    rules: newRules(),
  })
  const selectedAccount = computed(() =>
    accounts.value.find((a) => a.id === accountId.value),
  )
  const activeTask = computed(() =>
    tasks.value.find((t) => ['running', 'waiting_verification'].includes(t.state)),
  )
  const effectiveAi = computed(
    () => selectedAccount.value?.config.ai_override ?? savedAi.value,
  )
  const effectiveRules = computed(
    () => selectedAccount.value?.config.rules_override ?? savedRules.value,
  )
  function draftConfig(d: AccountDraft) {
    return {
      ...clone(d.config),
      ai_override: d.ownAi ? clone(d.ai) : null,
      rules_override: d.ownRules ? clone(d.rules) : null,
    }
  }
  const accountDirty = computed(() => {
    const saved = selectedAccount.value, d = draft.value
    return !!saved && d.id === saved.id && (
      d.name.trim() !== saved.name ||
      JSON.stringify(draftConfig(d)) !== JSON.stringify(saved.config)
    )
  })
  let polling: ReturnType<typeof setInterval> | undefined
  let controller: AbortController | undefined
  let resumeLoaded = false
  let refreshVersion = 0
  let loginTimer: ReturnType<typeof setTimeout> | undefined
  let loginController: AbortController | undefined
  let loginVersion = 0
  let importController: AbortController | undefined

  async function run(action: () => Promise<unknown>, message = '操作已完成') {
    pending.value++
    error.value = ''
    notice.value = ''
    try {
      await action()
      if (message) notice.value = message
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e)
      await nextTick()
      ;(document.getElementById('editor-error') ?? document.getElementById('error-summary'))?.focus()
    } finally {
      pending.value--
    }
  }
  async function refresh(mode: 'full' | 'progress' = 'full') {
    const id = accountId.value
    if (!id) return
    if (mode === 'progress' && controller) return
    const version = ++refreshVersion
    controller?.abort()
    const local = new AbortController()
    controller = local
    const query = `?account_id=${encodeURIComponent(id)}`
    try {
      const taskRequest = request(`/tasks${query}`, 'GET', undefined, local.signal)
      const [j, t, s, r, b] = await Promise.all([
        mode === 'progress' ? taskRequest.then(() => request(`/jobs${query}`, 'GET', undefined, local.signal)) : request(`/jobs${query}`, 'GET', undefined, local.signal),
        taskRequest,
        mode === 'progress' ? taskRequest.then(() => request(`/stats${query}`, 'GET', undefined, local.signal)) : request(`/stats${query}`, 'GET', undefined, local.signal),
        mode === 'full' ? request(`/resumes${query}`, 'GET', undefined, local.signal) : Promise.resolve(undefined),
        mode === 'full' ? request(`/blacklists${query}`, 'GET', undefined, local.signal) : Promise.resolve(undefined),
      ])
      if (id !== accountId.value || version !== refreshVersion) return
      jobs.value = j.items
      tasks.value = t
      stats.value = s
      if (r) resumes.value = r
      if (b) blacklist.value = b
      if (r && !resumeLoaded) {
        resumeLoaded = true
        resumeTitle.value = r[0]?.title || '我的简历'
        resumeContent.value = r[0]?.content || ''
        resumeTechnicalSkills.value = r[0]?.technical_skills || ''
        resumeSkillPractices.value = r[0]?.skill_practices || ''
      }
      if (selectedTask.value) await showEvents(selectedTask.value)
    } catch (e) {
      if (!local.signal.aborted) throw e
    } finally {
      if (controller === local) controller = undefined
    }
  }
  function editAccount(account?: Account) {
    if (account && account.id !== accountId.value) accountId.value = account.id
    draft.value = {
      id: account?.id ?? null,
      name: account?.name ?? '',
      config: clone(account?.config ?? newBoss()),
      ownAi: !!account?.config.ai_override,
      ownRules: !!account?.config.rules_override,
      ai: clone(account?.config.ai_override ?? { ...savedAi.value, id: null, has_api_key: false }),
      rules: clone(account?.config.rules_override ?? savedRules.value),
    }
    page.value = 'account'
  }
  function validateRules(value: Rules) {
    if (value.weights.reduce((sum, n) => sum + Number(n), 0) !== 100)
      throw new Error('五项评分权重合计必须为 100，请调整后保存。')
  }
  async function saveAccount() {
    const d = draft.value
    const contextAccount = accountId.value
    if (!d.config.keywords.length)
      throw new Error('请至少添加一个职位搜索关键词。')
    if (d.config.delay_max_seconds < d.config.delay_min_seconds)
      throw new Error('最大访问间隔不能小于最小访问间隔。')
    if (
      d.config.salary_min_yuan != null &&
      d.config.salary_max_yuan != null &&
      d.config.salary_min_yuan > d.config.salary_max_yuan
    )
      throw new Error('最低月薪不能高于最高月薪，请调整后保存。')
    if (d.ownRules) validateRules(d.rules)
    const config = draftConfig(d)
    const saved = await request<Account>(
      d.id ? `/accounts/${d.id}` : '/accounts',
      d.id ? 'PUT' : 'POST',
      { name: d.name.trim(), config },
    )
    accounts.value = await request('/accounts')
    if (draft.value !== d || accountId.value !== contextAccount) return
    if (accountId.value !== saved.id) {
      accountId.value = saved.id
      await nextTick()
    } else await refresh()
    editAccount(saved)
  }
  async function openBrowser() {
    const id = accountId.value
    stopLoginChecks()
    const version = loginVersion
    loginState.value = 'opening'
    loginError.value = ''
    try {
      const response = await request(`/accounts/${id}/login`, 'POST')
      if (id !== accountId.value || version !== loginVersion) return
      loginState.value = response.login_status || 'login_required'
      notice.value = loginState.value === 'logged_in' ? '账户窗口已唤起，当前已登录' : '账户窗口已唤起，扫码后状态会自动更新'
      await checkLogin(true)
    } catch (error) {
      if (id !== accountId.value || version !== loginVersion) return
      loginState.value = 'unavailable'
      throw error
    }
  }
  function stopLoginChecks() {
    loginVersion++
    clearTimeout(loginTimer)
    loginController?.abort()
    loginController = undefined
  }
  async function checkLogin(silent = false) {
    const id = accountId.value
    if (!id || loginController || loginState.value === 'opening') return
    clearTimeout(loginTimer)
    const version = loginVersion, local = new AbortController()
    let timedOut = false
    const timeout = setTimeout(() => { timedOut = true; local.abort() }, 8000)
    loginController = local
    try {
      const result = await request(`/accounts/${id}/login-status`, 'GET', undefined, local.signal)
      if (id !== accountId.value || version !== loginVersion) return
      if (result.status !== 'busy') loginState.value = result.status
      loginError.value = ''
    } catch (error) {
      if ((local.signal.aborted && !timedOut) || id !== accountId.value || version !== loginVersion) return
      loginState.value = 'unavailable'
      loginError.value = timedOut ? '登录状态检查超时，请检查浏览器后重试。' : error instanceof Error ? error.message : String(error)
      if (!silent) throw error
    } finally {
      clearTimeout(timeout)
      if (loginController === local) loginController = undefined
      if (id === accountId.value && version === loginVersion && !['browser_closed', 'unavailable'].includes(loginState.value))
        loginTimer = setTimeout(() => {
          if (document.hidden) { loginTimer = setTimeout(() => void checkLogin(true), 3000); return }
          void checkLogin(true)
        }, 3000)
    }
  }
  async function closeBrowser() {
    const id = accountId.value
    stopLoginChecks()
    const version = loginVersion
    try { await request(`/accounts/${id}/browser/close`, 'POST') }
    catch (error) {
      if (id !== accountId.value || version !== loginVersion) return
      await checkLogin(true)
      throw error
    }
    if (id !== accountId.value || version !== loginVersion) return
    loginState.value = 'browser_closed'
    loginError.value = ''
    notice.value = '账户窗口已关闭，登录数据保留；采集前请重新打开'
  }
  async function start(kind: 'collect' | 'score' | 'deliver') {
    if (accountDirty.value)
      throw new Error('当前账户配置有未保存的修改，请先回到账户配置点击“保存配置”，再开启任务。')
    await request(kind === 'deliver' ? '/delivery' : '/tasks', 'POST', { account_id: accountId.value, kind })
    await refresh()
  }
  async function previewCollectionData() {
    const id = accountId.value
    const preview = await request(`/accounts/${id}/collection-data`)
    if (accountId.value !== id) return
    clearConfirmation.value = ''
    collectionPreview.value = preview
  }
  function cancelClearCollection() {
    collectionPreview.value = null
    clearConfirmation.value = ''
  }
  async function clearCollectionData() {
    const preview = collectionPreview.value
    if (!preview || preview.account_id !== accountId.value || clearConfirmation.value !== '清空')
      throw new Error('请输入“清空”确认删除当前账户的采集数据。')
    await request(`/accounts/${preview.account_id}/collection-data`, 'DELETE', { confirmation: '清空' })
    if (accountId.value !== preview.account_id) return
    cancelClearCollection()
    jobs.value = []
    tasks.value = []
    stats.value = { events: {}, new_jobs: 0 }
    selectedJob.value = null
    selectedTask.value = null
    taskEvents.value = []
    await refresh()
    notice.value = '当前账户采集数据已清空，配置、简历、黑名单、登录数据和投递账本已保留。'
  }
  async function stop() {
    if (!activeTask.value) return
    await request(`/tasks/${activeTask.value.id}/stop`, 'POST')
    await refresh()
  }
  async function continueTask() {
    const task = activeTask.value
    if (!task || task.state !== 'waiting_verification') return
    try { await request(`/tasks/${task.id}/continue`, 'POST') }
    finally { await refresh() }
  }
  async function focusTaskBrowser() {
    const task = activeTask.value
    if (task?.state === 'waiting_verification')
      await request(`/tasks/${task.id}/browser/focus`, 'POST')
  }
  async function showEvents(task: any) {
    if (selectedTask.value?.id !== task.id) taskEvents.value = []
    selectedTask.value = task
    const id = accountId.value
    const events = await request(`/tasks/${task.id}/events`)
    if (accountId.value === id && selectedTask.value?.id === task.id)
      taskEvents.value = events
  }
  async function showEventJob(event: any) {
    if (!event.job_id) return
    const id = accountId.value, task = selectedTask.value?.id
    const query = new URLSearchParams({ account_id: id })
    if (event.detail?.match_id) query.set('match_id', event.detail.match_id)
    const view = await request(`/jobs/${encodeURIComponent(event.job_id)}?${query}`)
    if (accountId.value === id && selectedTask.value?.id === task) selectedJob.value = view
  }
  async function saveAi() {
    const value = clone(ai.value)
    const response = await request('/settings/ai', 'PUT', value)
    keyConfigured.value = response.key_configured
    const settings = response.ai ? response : await request('/settings')
    savedAi.value = settings.ai
    ai.value = clone(settings.ai)
    await refresh()
  }
  async function saveRules() {
    const value = clone(rules.value)
    validateRules(value)
    await request('/settings/rules', 'PUT', value)
    savedRules.value = value
    await refresh()
  }
  async function saveResume() {
    await request('/resumes', 'POST', {
      account_id: accountId.value,
      title: resumeTitle.value,
      content: resumeContent.value,
      technical_skills: resumeTechnicalSkills.value,
      skill_practices: resumeSkillPractices.value,
    })
    await refresh()
  }
  function cancelResumeImport() {
    importController?.abort()
    importController = undefined
  }
  async function importResume(event: Event) {
    const input = event.target as HTMLInputElement,
      file = input.files?.[0]
    if (!file) return
    const id = accountId.value, local = new AbortController()
    importController?.abort()
    importController = local
    try {
      const result = await readResumeFile(file, local.signal)
      if (local.signal.aborted || id !== accountId.value || importController !== local) return
      resumeContent.value = result.content
      resumeTitle.value = [...file.name].slice(0, 200).join('')
      notice.value = result.pages ? `已读取 ${result.pages} 页 PDF${result.emptyPages ? `，其中 ${result.emptyPages} 页没有可提取文字` : ''}，请核对后保存` : '简历文字已载入，请检查后保存'
    } catch (error) {
      if (!local.signal.aborted && id === accountId.value) throw error
    } finally {
      if (importController === local) importController = undefined
      input.value = ''
    }
  }
  async function saveBlacklist() {
    await request('/blacklists', 'POST', {
      ...black,
      account_id: accountId.value,
    })
    black.value = ''
    black.reason = ''
    await refresh()
  }
  async function removeBlacklist(id: string) {
    await request(`/blacklists/${id}`, 'DELETE')
    await refresh()
  }

  watch(accountId, () => {
    cancelClearCollection()
    notice.value = ''
    error.value = ''
    stopLoginChecks()
    importController?.abort()
    controller?.abort()
    refreshVersion++
    jobs.value = []
    tasks.value = []
    resumes.value = []
    blacklist.value = []
    stats.value = { events: {} }
    selectedJob.value = null
    selectedTask.value = null
    taskEvents.value = []
    loginState.value = 'unchecked'
    loginError.value = ''
    resumeLoaded = false
    resumeTitle.value = '我的简历'
    resumeContent.value = ''
    resumeTechnicalSkills.value = ''
    resumeSkillPractices.value = ''
    black.value = ''
    black.reason = ''
    if (page.value === 'account') editAccount(selectedAccount.value)
    void checkLogin(true)
    pending.value++
    void refresh()
      .catch(async (e) => {
        error.value = e instanceof Error ? e.message : String(e)
        await nextTick()
        document.getElementById('error-summary')?.focus()
      })
      .finally(() => {
        pending.value--
      })
  })
  onMounted(
    () =>
      void run(async () => {
        const boot = await bootstrap()
        desktop.value = boot.desktop === true
        connected.value = true
        const [a, s] = await Promise.all([
          request('/accounts'),
          request('/settings'),
        ])
        accounts.value = a
        savedAi.value = s.ai
        savedRules.value = s.rules
        ai.value = clone(s.ai)
        rules.value = clone(s.rules)
        keyConfigured.value = s.key_configured
        if (a.length) accountId.value = a[0].id
        polling = setInterval(() => {
          if (activeTask.value && !busy.value)
            void refresh('progress').catch((e) => {
              error.value = e instanceof Error ? e.message : String(e)
            })
        }, 3000)
      }, ''),
  )
  onUnmounted(() => {
    stopLoginChecks()
    importController?.abort()
    if (polling) clearInterval(polling)
    controller?.abort()
  })
  return {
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
    editAccount,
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
  }
}
