import type { Page } from '@playwright/test'

export async function mockWorkspace(page: Page, slowFirstAccount = false) {
  const ai = {
    base_url: 'https://example.test/v1',
    model: 'qwen-plus',
    api_key_env: 'TEST_AI_KEY',
    batch_size: 5,
    timeout_seconds: 90,
    prompt_version: 'evidence-v1',
  }
  const rules = {
    weights: [40, 25, 20, 10, 5],
    threshold: 80,
    minimum_core_coverage: 70,
    validity_months: 12,
    redelivery_months: 12,
  }
  const config = {
    keywords: ['Rust 后端开发', '软件工程师'],
    city_code: '101020100',
    salary_min_yuan: null,
    salary_max_yuan: null,
    max_jobs: 30,
    max_scrolls: 5,
    delay_min_seconds: 5,
    delay_max_seconds: 10,
    max_run_minutes: 30,
    daily_delivery_limit: 100,
    ai_override: null,
    rules_override: null,
  }
  const state = {
    loginStates: { 'account-a': 'browser_closed', 'account-b': 'browser_closed' } as Record<string, string>,
    loginRequests: [] as string[],
    collectionDeletes: [] as string[],
    clearedAccounts: new Set<string>(),
    eventRows: {} as Record<string, any[]>,
    eventViews: {} as Record<string, any>,
    jobRequests: [] as string[],
    accounts: [
      {
        id: 'account-a',
        name: '我的 Boss 账户',
        config: structuredClone(config),
      },
      {
        id: 'account-b',
        name: '备用求职账户',
        config: {
          ...structuredClone(config),
          keywords: ['后端开发'],
          city_code: '101010100',
        },
      },
    ] as any[],
    ai,
    rules,
    tasks: [
      {
        id: 'task-score',
        account_id: 'account-a',
        kind: 'score',
        state: 'completed',
        created_at: '2026-12-01T07:42:00',
        details: { progress: { total: 36, scored: 28, reused: 8, failed: 0 } },
      },
      {
        id: 'task-collect',
        account_id: 'account-a',
        kind: 'collect',
        state: 'completed',
        created_at: '2026-12-01T07:10:00',
        details: { progress: { total: 48, saved: 48, new: 12, failed: 0 } },
      },
      {
        id: 'task-previous',
        account_id: 'account-a',
        kind: 'collect',
        state: 'completed',
        created_at: '2026-11-30T09:15:00',
        details: { progress: { total: 30, saved: 30, new: 8 } },
      },
    ] as any[],
    resumes: [
      {
        id: 'resume-a',
        account_id: 'account-a',
        title: '后端开发工程师 · 求职简历',
        content:
          '五年后端开发经验，熟悉 Rust、MySQL、Redis 和分布式服务。负责订单平台与消息服务的设计和实现，使用 Rust 开发接口，完成数据库设计、性能优化和自动化测试。参与服务架构演进，能够独立定位线上故障并持续改进系统稳定性。',
        content_hash: 'test-only-resume-hash',
        created_at: '2026-11-28T03:30:00',
      },
    ] as any[],
    blacklist: [] as any[],
    jobs: [] as any[],
  }
  const titles = [
    'Rust 后端开发工程师',
    '高级后端研发工程师',
    '分布式系统开发工程师',
    'Rust 软件开发工程师',
    '基础架构工程师',
    '服务端开发工程师',
  ]
  const companies = [
    '远山科技 · 示例公司',
    '知行软件 · 示例公司',
    '云序科技 · 示例公司',
    '青禾数字 · 示例公司',
    '见山科技 · 示例公司',
    '明川软件 · 示例公司',
  ]
  const names = [
    'skills',
    'responsibilities',
    'experience',
    'industry',
    'education',
  ]
  for (let i = 0; i < 24; i++) {
    const score = [94, 91, 87, 85, 79, 75][i % 6] - Math.floor(i / 6) * 9
    const job = {
      id: `job-${i}`,
      account_id: 'account-a',
      platform_job_id: `test-job-${i}`,
      title: titles[i % 6],
      company: companies[i % 6],
      salary: ['25–35K · 14薪', '30–45K · 16薪', '25–40K', '20–35K · 14薪'][
        i % 4
      ],
      location: ['上海 · 浦东新区', '上海 · 徐汇区', '上海 · 长宁区'][i % 3],
      url: `https://www.zhipin.com/job_detail/test-job-${i}.html`,
      description:
        '负责 Rust 后端服务设计与开发，构建高可用、可扩展的分布式系统。\n参与核心业务接口、数据库与消息服务的开发、性能优化和自动化测试。\n要求熟悉 Rust、MySQL，有实际项目经验和良好的团队协作能力。',
      status: 'active',
      last_seen_at: '2026-12-01T07:30:00',
    }
    const matching =
      i >= 20
        ? null
        : {
            id: `match-${i}`,
            score,
            recommendation:
              score >= 80 ? 'eligible_preview' : 'below_threshold',
            evaluated_at: '2026-12-01T07:45:00',
            expires_at: '2027-12-01T07:45:00',
            result: {
              dimension_scores: names.map((name, k) => ({
                name,
                earned: Number(((rules.weights[k] * score) / 100).toFixed(1)),
                weight: rules.weights[k],
                applicable: true,
              })),
              assessment: {
                core_skill_coverage: 90,
                dimensions: names.map((name) => ({
                  name,
                  applicable: true,
                  rating: 4,
                  reason: '相关工作经历与职位要求契合，有实际项目和技能依据。',
                  jd_evidence: '要求熟悉 Rust、MySQL，有实际项目经验',
                  resume_evidence: '熟悉 Rust、MySQL、Redis 和分布式服务',
                })),
                gaps: ['需要进一步了解业务领域及团队的具体技术方案。'],
                hard_constraints: [
                  {
                    name: '相关后端开发经验',
                    status: 'pass',
                    jd_evidence: '有实际项目经验',
                    resume_evidence: '五年后端开发经验',
                  },
                ],
                greeting:
                  '您好，看到贵司的 Rust 后端岗位，我有五年后端开发经验，参与过订单平台和分布式服务建设，熟悉 Rust、MySQL 与性能优化，希望有机会进一步交流。',
              },
            },
          }
    state.jobs.push({
      job,
      matching,
      current: i < 18,
      eligible_preview: i < 18 && score >= 80,
      blacklist_reason: null,
    })
  }
  await page.route('**/api/**', async (route) => {
    const url = new URL(route.request().url()),
      path = url.pathname.replace(/^\/api/, ''),
      method = route.request().method()
    const body = route.request().postData()
      ? route.request().postDataJSON()
      : null
    const account = url.searchParams.get('account_id')
    if (['POST','PUT'].includes(method) && path.startsWith('/accounts') && body?.config?.ai_override) {
      const { api_key, ...config } = body.config.ai_override
      body.config.ai_override = { ...config, has_api_key: Boolean(api_key || config.has_api_key) }
    }
    let data: any = {},
      status = 200
    if (path === '/bootstrap')
      data = { token: 'mock-page-token', delivery_enabled: false }
    else if (path === '/accounts' && method === 'GET') data = state.accounts
    else if (path === '/accounts' && method === 'POST') {
      data = { id: `account-new-${state.accounts.length}`, ...body }
      state.accounts.push(data)
    } else if (/^\/accounts\/[^/]+$/.test(path) && method === 'PUT') {
      const id = path.split('/')[2]
      data = { id, ...body }
      state.accounts = state.accounts.map((a) => (a.id === id ? data : a))
    } else if (path.endsWith('/collection-data')) {
      const id = path.split('/')[2]
      const active = state.tasks.some(t => t.account_id === id && ['running', 'waiting_verification'].includes(t.state))
      const items = state.jobs.filter(j => j.job.account_id === id)
      if (method === 'DELETE') {
        if (active || body?.confirmation !== '清空') {
          status = 400
          data = { error: '请先停止任务，并输入“清空”确认。' }
        } else {
          state.collectionDeletes.push(id)
          state.clearedAccounts.add(id)
          state.jobs = state.jobs.filter(j => j.job.account_id !== id)
          state.tasks = state.tasks.filter(t => t.account_id !== id)
          data = { account_id: id, deleted: { jobs: items.length } }
        }
      } else data = { account_id: id, account_name: state.accounts.find(a => a.id === id)?.name, can_clear: !active, counts: { jobs: items.length, snapshots: items.length, matches: items.filter(j => j.matching).length, tasks: state.tasks.filter(t => t.account_id === id).length, events: state.clearedAccounts.has(id) ? 0 : 48 } }
    } else if (path.endsWith('/login-status')) data = { status: state.loginStates[path.split('/')[2]] || 'browser_closed' }
    else if (path.endsWith('/login')) {
      const id=path.split('/')[2]
      state.loginRequests.push(id)
      if(state.loginStates[id]!=='logged_in')state.loginStates[id]='login_required'
      data = { status: 'browser_opened', login_status:state.loginStates[id] }
    } else if (path.endsWith('/browser/close')) {
      const id=path.split('/')[2]
      state.loginStates[id]='browser_closed'
      data={status:'browser_closed'}
    }
    else if (path === '/settings')
      data = { ai: state.ai, rules: state.rules, key_configured: true }
    else if (path === '/settings/ai') {
      const { api_key, ...config } = body
      state.ai = { ...config, has_api_key: Boolean(api_key || state.ai.has_api_key) }
      data = { saved: true, ai: state.ai, key_configured: true }
    } else if (path === '/settings/rules') {
      state.rules = body
      data = { saved: true }
    } else if (path === '/ai/test') data = { ok: true }
    else if (path === '/jobs')
      data = {
        items: state.jobs.filter(j => j.job.account_id === account),
        limit: 1000,
        delivery_enabled: false,
      }
    else if (/^\/jobs\/[^/]+$/.test(path)) {
      state.jobRequests.push(url.pathname + url.search)
      const job = state.jobs.find(j => j.job.id === path.split('/')[2] && j.job.account_id === account)
      const matchId = url.searchParams.get('match_id')
      data = matchId && state.eventViews[matchId] ? state.eventViews[matchId] : job && (!matchId || matchId === job.matching?.id) ? { ...job, event_match: !!matchId } : null
      if (!data || data.job.account_id !== account || data.job.id !== path.split('/')[2]) {
        status = 404; data = { error: '职位或评分不存在' }
      }
    }
    else if (path === '/tasks' && method === 'GET')
      data = state.tasks.filter((t) => t.account_id === account)
    else if (path === '/tasks' && method === 'POST') {
      data = {
        id: `task-new-${state.tasks.length}`,
        ...body,
        state: 'running',
        details: body.kind === 'collect' ? { snapshot: { boss_config: structuredClone(state.accounts.find(a => a.id === body.account_id)?.config) } } : {},
        created_at: '2026-12-01T09:00:00',
      }
      state.tasks.unshift(data)
    } else if (path.endsWith('/stop')) {
      const id = path.split('/')[2]
      state.tasks.forEach((t) => {
        if (t.id === id) t.state = 'cancelled'
      })
      data = { status: 'stopping' }
    } else if (path.endsWith('/events'))
      data = state.eventRows[path.split('/')[2]] ?? [
        {
          id: 2, job_id: 'job-0', job_title: state.jobs[0]?.job.title, job_company: state.jobs[0]?.job.company, job_url: state.jobs[0]?.job.url, platform_job_id: state.jobs[0]?.job.platform_job_id,
          kind: 'scored',
          detail: { score: 94, match_id: 'match-0' },
          created_at: '2026-12-01T07:45:00',
        },
        {
          id: 1, job_id: 'job-1', job_title: state.jobs[1]?.job.title, job_company: state.jobs[1]?.job.company, job_url: state.jobs[1]?.job.url, platform_job_id: state.jobs[1]?.job.platform_job_id,
          kind: 'viewed',
          detail: { new: true },
          created_at: '2026-12-01T07:40:00',
        },
      ]
    else if (path === '/stats')
      data =
        account === 'account-a' && !state.clearedAccounts.has(account)
          ? {
              events: { viewed: 48, scored: 36 },
              new_jobs: 12,
              delivery: null,
              totals: { jobs: state.jobs.filter(j => j.job.account_id === account).length, delivery_sent: null },
              delivery_enabled: false,
              feedback: null,
            }
          : { events: {}, new_jobs: 0, delivery: null, totals: { jobs: 0, delivery_sent: null }, delivery_enabled: false, feedback: null }
    else if (/^\/resumes\/[^/]+\/profile$/.test(path) && method === 'GET')
      data = { resume_id: path.split('/')[2], state: 'empty', profile: null, reason: '当前简历尚未生成AI精简资料。开启AI评分且有职位需要新评分时，会先整理并保存资料。' }
    else if (path === '/resumes' && method === 'GET')
      data = state.resumes.filter((r) => r.account_id === account)
    else if (path === '/resumes') {
      data = { ...body, id: 'resume-new', created_at: '2026-12-01T09:00:00' }
      state.resumes.unshift(data)
    } else if (path === '/blacklists' && method === 'GET')
      data = state.blacklist.filter((b) => b.account_id === account)
    else if (path === '/blacklists') {
      data = { ...body, id: `blacklist-${state.blacklist.length}` }
      state.blacklist.push(data)
    } else if (path.startsWith('/blacklists/') && method === 'DELETE') {
      state.blacklist = state.blacklist.filter(
        (b) => b.id !== path.split('/')[2],
      )
      data = { removed: true }
    } else if (path === '/delivery') {
      status = 501
      data = { error: '当前没有真实投递执行器' }
    } else {
      status = 404
      data = { error: `模拟接口不存在：${method} ${path}` }
    }
    if (slowFirstAccount && account === 'account-a')
      await new Promise((resolve) => setTimeout(resolve, 250))
    await route.fulfill({
      status,
      contentType: 'application/json',
      body: JSON.stringify(data),
    })
  })
  return state
}
