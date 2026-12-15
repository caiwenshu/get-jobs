// Documentation capture only: synthetic data, static preview, no business server.
import { mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'
import { test, expect } from '@playwright/test'
import { mockScoreAudit } from '../e2e/score-audit-fixtures'

test('capture public README screens with synthetic data', async ({ page }) => {
  const output = resolve(import.meta.dirname, '../../doc/imgs/readme')
  await mkdir(output, { recursive: true })
  const issues: string[] = []
  const writes: string[] = []
  page.on('pageerror', e => issues.push(e.message))
  page.on('console', message => { if (message.type() === 'error') issues.push(message.text()) })
  // Route interception is installed before navigation. External links are never followed.
  await page.route('**/*', route => {
    const url = new URL(route.request().url())
    return url.origin === 'http://127.0.0.1:8099'
      ? route.continue()
      : route.abort('blockedbyclient')
  })
  const demo = await mockScoreAudit(page)
  const state = demo.workspace
  state.accounts[0].name = '演示账户（虚构数据）'
  state.accounts[1].name = '备用演示账户'
  state.loginStates['account-a'] = 'logged_in'
  state.ai.model = 'deepseek-flash'
  state.ai.batch_size = 3
  state.rules.threshold = 70
  state.rules.minimum_core_coverage = 50
  state.accounts[0].config.salary_min_yuan = 20000
  state.accounts[0].config.salary_max_yuan = 50000
  state.jobs.splice(6)
  state.resumes[0].title = '后端开发工程师 · 演示简历'
  state.resumes[0].content = '五年后端开发经验，熟悉 Rust、MySQL、Redis 与分布式服务。负责订单平台和消息服务，完成接口开发、数据库设计、性能优化与自动化测试。使用 Docker 交付服务，参与监控告警和线上问题定位。'
  state.resumes[0].technical_skills = 'Rust、MySQL、Redis、Docker'
  state.resumes[0].created_at = '2026-12-10T00:00:00'
  const skillNames = ['Rust 服务开发', 'MySQL 数据库设计', '接口开发与自动化测试', 'Docker 容器交付', 'Redis 缓存与集群']
  const jdEvidence = ['使用 Rust 设计并实现后端业务服务。', '熟悉 MySQL 数据库设计与性能优化。', '独立完成接口开发和自动化测试。', '使用 Docker 完成服务交付。', '熟悉 Redis 缓存及集群方案。']
  const resumeEvidence = ['熟悉 Rust、MySQL、Redis 与分布式服务', '完成接口开发、数据库设计、性能优化与自动化测试', '完成接口开发、数据库设计、性能优化与自动化测试', '使用 Docker 交付服务', '熟悉 Rust、MySQL、Redis 与分布式服务']
  const ratings = [[4, 4, 3, 4, 4], [4, 4, 3, 2, 4], [4, 3, 3, 2, 3], [3, 3, 3, 3, 3], [3, 3, 2, 2, 2], [2, 2, 3, 2, 2]]
  for (const [index, item] of state.jobs.entries()) {
    item.job.recruiter = '招聘负责人（示例）'
    item.job.last_seen_at = '2026-12-10T00:40:00'
    item.job.description = jdEvidence.join('\n')
    item.current = true
    item.matching.evaluated_at = '2026-12-10T01:10:00'
    item.matching.expires_at = '2027-12-10T01:10:00'
    const result = item.matching.result
    result.dimension_scores.forEach((dimension: any, i: number) => {
      dimension.earned = state.rules.weights[i]! * ratings[index]![i]! / 4
      result.assessment.dimensions[i].rating = ratings[index]![i]
    })
    item.matching.score = Math.round(result.dimension_scores.reduce((sum: number, d: any) => sum + d.earned, 0) * 10) / 10
    item.eligible_preview = item.matching.score >= 70
    item.matching.recommendation = item.eligible_preview ? 'eligible_preview' : 'below_threshold'
    result.core_coverage = { protocol: 'core-skills-v1', matched: 4, partial: 1, missing: 0, earned: 4.5, total: 5, percentage: 90, minimum: 50, passed: true }
    result.assessment.core_skill_coverage = 90
    result.assessment.core_skills = skillNames.map((name, i) => ({
      name, status: i < 4 ? 'matched' : 'partial',
      reason: i < 4 ? '简历明确记录相关技术及交付实践。' : '有 Redis 使用经历，集群设计和规模仍需进一步确认。',
      jd_evidence: jdEvidence[i], resume_evidence: resumeEvidence[i],
    }))
    result.assessment.greeting = `您好，看到${item.job.company.replace(' · 示例公司', '')}的${item.job.title}岗位。我有五年后端开发经验，参与过订单平台与消息服务建设，熟悉 Rust、MySQL 和自动化测试，希望有机会交流团队的技术方向。`
  }
  state.tasks.splice(0, state.tasks.length,
    { id: 'task-deliver-demo', account_id: 'account-a', kind: 'deliver', state: 'completed', created_at: '2026-12-10T01:25:00', details: { progress: { total: 2, sent: 2, skipped: 0, failed: 0 } } },
    { id: 'task-score', account_id: 'account-a', kind: 'score', state: 'completed', created_at: '2026-12-10T01:10:00', details: { progress: { total: 6, scored: 5, reused: 1, failed: 0 } } },
    { id: 'task-collect', account_id: 'account-a', kind: 'collect', state: 'completed', created_at: '2026-12-10T00:40:00', details: { progress: { total: 6, saved: 6, new: 6, failed: 0 } } },
  )
  // Keep the audit list consistent with the demo jobs, including an explicit human check.
  demo.records['account-a']!.splice(6)
  demo.records['account-a']!.forEach((record, index) => {
    const item = state.jobs[index]
    record.audit.job_snapshot = structuredClone(item.job)
    record.audit.score = item.matching.score
    record.audit.match_id = item.matching.id
    record.audit.result_json = structuredClone(item.matching.result)
    record.audit.outcome = 'success'
    record.audit.error_code = null
    record.audit.error_message = null
    record.audit.review_state = index < 2 ? 'checked' : 'pending'
    record.audit.created_at = '2026-12-10T01:10:00'
    record.resume = structuredClone(state.resumes[0])
    record.historical_io_missing = false
    record.call = structuredClone(demo.records['account-a']![0].call)
    record.call.id = `call-demo-${index}`
    record.call.rules_json = structuredClone(state.rules)
    record.call.response_json.choices[0].message.content = JSON.stringify({ results: [item.matching.result.assessment] })
  })
  await page.route('**/api/bootstrap', route => route.fulfill({ json: { token: 'readme-demo-only', delivery_enabled: true, desktop: false } }))
  await page.route('**/api/jobs?**', route => route.fulfill({ json: { items: state.jobs, limit: 1000, delivery_enabled: true } }))
  await page.route('**/api/stats?**', route => route.fulfill({ json: {
    events: { viewed: 10, scored: 5 }, new_jobs: 6,
    totals: { jobs: 6, delivery_sent: 2 }, delivery: { sent: 2 }, delivery_enabled: true, feedback: null,
  } }))
  await page.route('**/api/delivery?**', route => route.fulfill({ json: {
    ready: true,
    items: state.jobs.slice(2, 4).map(item => ({ job: item.job, matching: item.matching })),
    eligible_count: 2, round_limit: 30,
    quota: { day: '2026-12-10', used: 2, sent: 2, unknown: 0, limit: 100, remaining: 98 },
    history: state.jobs.slice(0, 2).map((item, i) => ({
      id: `attempt-demo-${i}`, state: 'sent', job_snapshot: item.job,
      greeting: item.matching.result.assessment.greeting,
      reason: '演示记录：已确认对应的自定义问候消息。', created_at: '2026-12-10T01:25:00',
    })),
  } }))
  // Latest handler wins: no click in this script can reach a write handler or a backend.
  await page.route('**/api/**', route => {
    if (route.request().method() === 'GET') return route.fallback()
    writes.push(route.request().url())
    return route.fulfill({ status: 405, json: { error: '演示截图禁止写请求' } })
  })
  await page.clock.setFixedTime(new Date('2026-12-10T02:30:00Z'))
  await page.goto('/')
  await expect(page.getByRole('heading', { name: '求职工作台', exact: true })).toBeVisible()
  await expect(page.getByRole('article', { name: '累计入库职位' }).locator('strong')).toHaveText('6')
  await expect(page.getByRole('article', { name: '累计投递成功' }).locator('strong')).toHaveText('2')
  await page.evaluate(() => document.fonts.ready)
  const capture = async (name: string, fullPage = true) => {
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
    await page.screenshot({ path: resolve(output, name), fullPage, animations: 'disabled' })
  }
  await page.setViewportSize({ width: 1440, height: 1040 })
  await capture('workbench.png', false)
  await page.setViewportSize({ width: 1440, height: 1120 })
  const nav = async (name: string) => page.getByRole('navigation', { name: '主导航' }).getByRole('button', { name, exact: true }).click()
  await nav('职位与评分')
  await expect(page.locator('.job-table tbody tr')).toHaveCount(6)
  await capture('matching.png')
  await page.getByRole('button', { name: '查看详情', exact: true }).first().click()
  const drawer = page.locator('.job-detail-drawer.ant-drawer-open')
  await expect(drawer.locator('.coverage-formula')).toContainText('90%')
  await capture('matching-details.png', false)
  await drawer.getByRole('button', { name: 'Close', exact: true }).click()
  await nav('评分审计')
  await expect(page.locator('.audit-table tbody tr')).toHaveCount(6)
  await expect(page.locator('.audit-table tbody tr').first()).toContainText('已核查')
  await capture('score-audit.png')
  await nav('职位投递')
  await expect(page.getByRole('region', { name: '本轮投递候选' }).locator('tbody tr')).toHaveCount(2)
  await expect(page.getByRole('region', { name: '首次投递记录' }).locator('tbody tr')).toHaveCount(2)
  await capture('delivery.png')
  expect(issues).toEqual([])
  expect(writes).toEqual([])
})
