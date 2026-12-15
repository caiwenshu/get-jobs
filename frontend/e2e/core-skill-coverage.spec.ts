import { test, expect, type Page } from '@playwright/test'
import { mockScoreAudit } from './score-audit-fixtures'

async function fixture(page: Page) {
  const state = await mockScoreAudit(page)
  const result = state.workspace.jobs[0].matching.result
  result.core_coverage = {
    protocol: 'core-skills-v1', matched: 6, partial: 1, missing: 3,
    earned: 6.5, total: 10, percentage: 65, minimum: 70, passed: false,
  }
  result.assessment.core_skill_coverage = 65
  const names = ['Rust', 'MySQL', '接口开发', '自动化测试', '数据库设计', '团队协作', 'Redis', '分布式锁', '容器部署', '链路追踪']
  result.assessment.core_skills = names.map((name, i) => ({
    name, status: i < 6 ? 'matched' : i === 6 ? 'partial' : 'missing',
    reason: i < 6 ? `简历明确记录${name}实践。` : i === 6 ? '简历提及Redis缓存，尚未体现高并发场景。' : `简历未体现${name}，不能从其他开发经验推断。`,
    jd_evidence: `岗位要求${name}项目经验。`,
    resume_evidence: i < 7 ? `参与${name}相关开发。` : null,
  }))
  state.workspace.jobs[0].matching.score = 80.9
  state.workspace.jobs[0].matching.recommendation = 'below_threshold'
  state.workspace.jobs[0].eligible_preview = false
  const record = state.records['account-a']![0]
  record.audit.score = 80.9
  record.audit.result_json = structuredClone(result)
  // Raw output remains independently inspectable; it does not invent Rust's percentage.
  const raw = structuredClone(result.assessment)
  delete raw.core_skill_coverage
  record.call.response_json.choices[0].message.content = JSON.stringify({ results: [raw] })
  return state
}

async function navigate(page: Page, name: string) {
  await page.getByRole('navigation', { name: '主导航' }).getByRole('button', { name, exact: true }).click()
}

test('总分80.9未过核心门槛时，职位与审计展示相同明细、公式及当时门槛', async ({ page }, info) => {
  const state = await fixture(page)
  const errors: string[] = [], calls: string[] = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('request', req => { if (req.method() === 'POST' && req.url().includes('/api/tasks')) calls.push(req.url()) })
  await page.goto('/')
  await navigate(page, '职位与评分')
  const row = page.locator('.job-table tbody tr').filter({ hasText: '80.9' })
  await expect(row).toContainText('80.9')
  await expect(row).toContainText('未达条件')
  await expect(row).toContainText('核心技能 65% / 门槛 70%')
  await row.getByRole('button', { name: '查看详情', exact: true }).click()
  const job = page.locator('.job-detail-drawer.ant-drawer-open')
  const coverage = job.locator('.core-coverage')
  await expect(coverage).toContainText('核心技能覆盖率不足：65%')
  await expect(coverage.locator('.coverage-formula')).toContainText('满足 6 项 × 1 ＋ 部分满足 1 项 × 0.5）÷ 10 项')
  await expect(coverage.getByRole('table')).toHaveAccessibleName('核心技能逐项判断、计入份额与原文依据')
  await expect(coverage.locator('tbody tr')).toHaveCount(10)
  const partial = coverage.locator('tbody tr').filter({ hasText: '7. Redis' })
  await expect(partial).toContainText('部分满足')
  await expect(partial).toContainText('0.5 / 1')
  await expect(partial).toContainText('尚未体现高并发场景')
  await expect(partial).toContainText('岗位要求Redis项目经验。')
  await expect(partial).toContainText('参与Redis相关开发。')
  await expect(coverage.locator('tbody tr').filter({ hasText: '8. 分布式锁' })).toContainText('不代表候选人一定不会')
  await coverage.screenshot({ path: info.outputPath('coverage-job-desktop.png') })
  const formula = await coverage.locator('.coverage-formula').textContent()
  await job.getByRole('button', { name: '审计这次评分', exact: true }).click()
  const audit = page.locator('.score-audit-drawer.ant-drawer-open')
  await expect(audit.locator('.core-coverage .coverage-formula')).toHaveText(formula || '')
  await expect(audit.locator('.core-coverage')).toContainText('本次评分门槛 70%')
  // Later settings cannot rewrite the gate used by the historical audit.
  state.workspace.rules.minimum_core_coverage = 60
  await expect(audit.locator('.core-coverage')).toContainText('本次评分门槛 70%')
  await audit.getByRole('tab', { name: '原始交互', exact: true }).click()
  await expect(audit).toContainText('core_skills')
  expect(calls).toEqual([])
  expect(errors).toEqual([])
})

test('窄屏表格转为技能卡片，可通过键盘进入滚动区，旧估计值不补造明细', async ({ page }, info) => {
  await fixture(page)
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.getByRole('button', { name: '打开导航', exact: true }).click()
  await page.getByRole('navigation', { name: '主导航' }).getByRole('button', { name: '评分审计', exact: true }).last().click()
  await page.locator('.audit-table tbody tr').first().getByRole('button', { name: '审计评分', exact: true }).click()
  const drawer = page.locator('.score-audit-drawer.ant-drawer-open')
  const coverage = drawer.locator('.core-coverage')
  const region = coverage.getByRole('region', { name: '核心技能覆盖率与依据' })
  await region.focus()
  await expect(region).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(coverage.locator('thead')).toBeHidden()
  expect(await drawer.locator('.ant-drawer-body').evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true)
  await coverage.screenshot({ path: info.outputPath('coverage-audit-mobile.png') })
  await drawer.getByRole('button', { name: 'Close', exact: true }).click()
  await page.getByLabel('职位或公司').fill('历史评分')
  await page.getByRole('button', { name: '查询', exact: true }).click()
  await page.getByRole('button', { name: '审计评分', exact: true }).click()
  await expect(drawer.locator('.core-coverage')).toContainText('历史估计值，未记录逐项技能明细')
  await expect(drawer.locator('.core-coverage tbody')).toHaveCount(0)
})
