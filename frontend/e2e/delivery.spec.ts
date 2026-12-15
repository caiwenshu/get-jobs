import { test, expect } from '@playwright/test'
import { mockWorkspace } from './fixtures'

test('preview is read-only; explicit start/stop, quota and unknown-result review are distinct', async ({
  page,
}, testInfo) => {
  const workspace = await mockWorkspace(page)
  const job = workspace.jobs[0]
  const history: any[] = []
  let starts = 0,
    reviews = 0
  await page.route('**/api/delivery**', async (route) => {
    const method = route.request().method(),
      url = new URL(route.request().url())
    let data: any
    if (method === 'GET')
      data = {
        ready: true,
        items:
          url.searchParams.get('account_id') === 'account-a'
            ? [{ job: job.job, matching: job.matching }]
            : [],
        eligible_count: 1,
        round_limit: 30,
        quota: {
          day: '2026-12-07',
          used: 1,
          sent: 0,
          unknown: history.filter((r) => r.state === 'unknown').length,
          limit: 100,
          remaining: 99,
        },
        history,
      }
    else if (url.pathname.endsWith('/resolve')) {
      reviews++
      expect(route.request().postDataJSON()).toMatchObject({
        account_id: 'account-a',
        sent: false,
      })
      history[0].state = 'failed'
      data = { saved: true }
    } else {
      starts++
      expect(route.request().postDataJSON().account_id).toBe('account-a')
      data = {
        id: 'delivery-task',
        kind: 'deliver',
        account_id: 'account-a',
        state: 'running',
        created_at: '2026-12-07T06:00:00',
        details: { progress: { total: 1, sent: 0, skipped: 0 } },
      }
      workspace.tasks.unshift(data)
    }
    await route.fulfill({ json: data })
  })
  await page.goto('/')
  await page.getByRole('button', { name: '前往职位投递', exact: true }).click()
  await expect(
    page.getByRole('heading', { name: '职位投递', exact: true }),
  ).toBeVisible()
  await expect(
    page.getByRole('region', { name: '本轮投递候选' }),
  ).toContainText(job.matching.result.assessment.greeting)
  expect(starts).toBe(0)
  await page
    .getByRole('button', { name: '一键投递达标职位', exact: true })
    .click()
  await expect(
    page.getByRole('button', { name: '停止当前任务', exact: true }),
  ).toBeEnabled()
  await expect(
    page.getByRole('button', { name: '一键投递达标职位', exact: true }),
  ).toBeDisabled()
  expect(starts).toBe(1)
  await page.getByRole('button', { name: '停止当前任务', exact: true }).click()
  history.push({
    id: 'attempt-unknown',
    state: 'unknown',
    job_snapshot: job.job,
    greeting: job.matching.result.assessment.greeting,
    reason: '尚无成功回执',
    created_at: '2026-12-07T06:00:00',
  })
  await page
    .getByRole('button', { name: '刷新候选与记录', exact: true })
    .click()
  await expect(
    page.getByRole('button', { name: '一键投递达标职位', exact: true }),
  ).toBeDisabled()
  await expect(
    page.getByRole('button', { name: '确认未发送', exact: true }),
  ).toBeEnabled()
  await expect(page.getByText('实际问候',{exact:true})).toHaveCount(0)
  await page.getByText('本次自定义文案',{exact:true}).click()
  await expect(page.getByText('这是本次拟发送的文案，是否发出请结合发送状态与 Boss 会话核对。')).toBeVisible()
  await expect(page.getByText(/若仅发出平台默认问候/)).toBeVisible()
  await page.getByRole('button', { name: '确认未发送', exact: true }).click()
  await expect(
    page.getByText(
      '已记录为确认未发送，释放去重和额度；下次点击启动才会重试。',
    ),
  ).toBeVisible()
  expect(starts).toBe(1)
  expect(reviews).toBe(1)
  await page.setViewportSize({ width: 390, height: 844 })
  await page.screenshot({
    path: testInfo.outputPath('delivery-mobile.png'),
    fullPage: true,
  })
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true)
})

test('missing ledger and no candidates cannot send; changing accounts reloads preview', async ({
  page,
}) => {
  await mockWorkspace(page)
  let calls = 0
  await page.route('**/api/delivery**', async (route) => {
    expect(route.request().method()).toBe('GET')
    calls++
    const account = new URL(route.request().url()).searchParams.get(
      'account_id',
    )
    await route.fulfill({
      json:
        account === 'account-a'
          ? {
              ready: false,
              reason: '请先执行 backend/sql/upgrade_delivery.sql',
              items: [],
              history: [],
            }
          : {
              ready: true,
              items: [],
              history: [],
              quota: {
                day: '2026-12-07',
                used: 100,
                sent: 100,
                unknown: 0,
                limit: 100,
                remaining: 0,
              },
              round_limit: 30,
            },
    })
  })
  await page.goto('/')
  await page.getByRole('button', { name: '前往职位投递', exact: true }).click()
  await expect(
    page.getByText('请先执行 backend/sql/upgrade_delivery.sql'),
  ).toBeVisible()
  await expect(
    page.getByRole('button', { name: '一键投递达标职位', exact: true }),
  ).toBeDisabled()
  await page.locator('#current-account').selectOption('account-b')
  await expect(
    page.getByText('暂无可投递职位。', { exact: false }),
  ).toBeVisible()
  await expect(
    page.getByText('请先执行 backend/sql/upgrade_delivery.sql'),
  ).toHaveCount(0)
  await expect(
    page.getByRole('button', { name: '一键投递达标职位', exact: true }),
  ).toBeDisabled()
  expect(calls).toBeGreaterThanOrEqual(2)
})

test('missing recruiter shows the specific job exclusion without starting delivery or rescoring', async ({ page }) => {
  const workspace = await mockWorkspace(page)
  const initialTasks = workspace.tasks.length
  const item = workspace.jobs[0]
  await page.route('**/api/delivery**', async route => {
    expect(route.request().method()).toBe('GET')
    await route.fulfill({ json: {
      ready: true, items: [], history: [], eligible_count: 0, excluded_count: 1,
      excluded: [{ job_id: item.job.id, match_id: item.matching.id, title: item.job.title, company: item.job.company, reason: '公司或招聘者资料缺失，无法可靠去重；请重新采集' }],
      quota: { day: '2026-12-08', used: 0, sent: 0, unknown: 0, limit: 100, remaining: 100 }, round_limit: 30,
    } })
  })
  await page.goto('/')
  await page.getByRole('button', { name: '前往职位投递', exact: true }).click()
  await expect(page.getByText('请查看下方逐职位排除原因', { exact: false })).toBeVisible()
  await page.getByText('未进入候选的职位（1）', { exact: true }).click()
  await expect(page.getByText('公司或招聘者资料缺失，无法可靠去重；请重新采集', { exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: '一键投递达标职位', exact: true })).toBeDisabled()
  expect(workspace.tasks).toHaveLength(initialTasks)
})

test('recipient mismatch task record shows frozen/current names and the linked job without starting a task', async ({ page }) => {
  const workspace = await mockWorkspace(page)
  const task = workspace.tasks[0], item = workspace.jobs[0]
  task.kind = 'deliver'
  task.state = 'failed'
  task.details = { progress: { total:1, processed:1, sent:0, skipped:1 } }
  workspace.eventRows[task.id] = [{
    id: 901, kind: 'delivery_recipient_mismatch', job_id: item.job.id,
    job_title: item.job.title, job_company: item.job.company, job_url: item.job.url,
    platform_job_id: item.job.platform_job_id, created_at: '2026-12-09T00:11:31',
    detail: { phase:'preflight', changed_fields:['recruiter'],
      message:'发送前身份核对未通过（招聘者姓名）。冻结招聘者「谷女士」；页面招聘者「谷女士 刚刚活跃」。尚未点击沟通；请核对本次页面资料。',
      match_id: item.matching.id,
    },
  }]
  const count = workspace.tasks.length
  await page.goto('/')
  await page.getByRole('button', { name:'查看记录', exact:true }).first().click()
  const record = page.locator('.event-timeline')
  await expect(record).toContainText('发送前身份核对')
  await expect(record).toContainText('冻结招聘者「谷女士」')
  await expect(record).toContainText('页面招聘者「谷女士 刚刚活跃」')
  await expect(record).toContainText('尚未点击沟通')
  await expect(record.getByRole('link', { name:item.job.title })).toHaveAttribute('href',item.job.url)
  expect(workspace.tasks).toHaveLength(count)
})

test('prepared custom greeting event distinguishes platform default from the pending custom send',async({page})=>{
  const workspace=await mockWorkspace(page),task=workspace.tasks[0],item=workspace.jobs[0]
  task.kind='deliver';task.state='failed'
  workspace.eventRows[task.id]=[{
    id:902,kind:'delivery_greeting_prepared',job_id:item.job.id,job_title:item.job.title,job_company:item.job.company,job_url:item.job.url,
    platform_job_id:item.job.platform_job_id,created_at:'2026-12-09T03:07:46',
    detail:{match_id:item.matching.id,message:'本次新建联系已出现平台默认问候；自定义文案已填写，尚待发送并核验对应消息'},
  }]
  await page.goto('/')
  await page.getByRole('button',{name:'查看记录',exact:true}).first().click()
  const record=page.locator('.event-timeline')
  await expect(record).toContainText('自定义问候已填写')
  await expect(record).toContainText('尚待发送并核验对应消息')
})
