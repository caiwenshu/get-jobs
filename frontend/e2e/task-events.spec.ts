import { test, expect } from '@playwright/test'
import { mockWorkspace } from './fixtures'

test('任务事件关联正确职位，历史评分打开当时JD，关闭后仍可返回记录', async ({ page }, info) => {
  const state = await mockWorkspace(page)
  const errors: string[] = []
  page.on('pageerror', e => errors.push(e.message))
  page.on('console', m => { if (['error', 'warning'].includes(m.type())) errors.push(m.text()) })
  const previous = structuredClone(state.jobs[0])
  previous.matching.id = 'past-match'
  previous.matching.score = 94
  previous.job.title = '历史 Rust 岗位'
  previous.job.description = '这是本次评分当时保存的职位原文，要求Rust和MySQL；后续新JD不应替代它。'
  Object.assign(previous, { current: false, event_match: true, historical_job: true })
  state.eventViews['past-match'] = previous
  state.jobs[0].matching.score = 61
  state.jobs[0].job.description = '新的职位描述，不是旧任务的输入。'
  state.eventRows['task-score'] = [
    { id: 9, job_id: null, kind: 'task_error', detail: { error: '简历资料准备失败，尚未开始岗位匹配：第1条证据编号不存在' }, created_at: '2026-12-05T15:49:18' },
    { id: 8, job_id: 'job-0', job_title: previous.job.title, job_company: previous.job.company, job_url: `${previous.job.url}?securityId=must-not-render`, platform_job_id: previous.job.platform_job_id, kind: 'scored', detail: { score: 94, match_id: 'past-match' }, created_at: '2026-12-05T15:48:18' },
    { id: 7, job_id: 'job-1', job_title: state.jobs[1].job.title, job_company: state.jobs[1].job.company, job_url: state.jobs[1].job.url, kind: 'salary_filtered', detail: { reason: '与期望月薪无交集' }, created_at: '2026-12-05T15:47:18' },
  ]
  await page.goto('/')
  await expect(page).toHaveTitle(/Get Jobs|求职/i)
  await page.locator('.task-table').getByRole('button', { name: '查看记录', exact: true }).first().click()
  const events = page.locator('.task-record-drawer.ant-drawer-open')
  const rows = events.locator('.event-timeline li')
  await expect(rows.nth(0)).toContainText('任务级记录 · 不对应单个职位')
  await expect(rows.nth(0).getByRole('link')).toHaveCount(0)
  await expect(rows.nth(1)).toContainText('匹配得分 94 分')
  await expect(rows.nth(1).getByRole('link')).toHaveAttribute('href', previous.job.url)
  await expect(rows.nth(2).getByRole('link')).toHaveAttribute('href', state.jobs[1].job.url)
  await expect(events).not.toContainText('must-not-render')
  await page.screenshot({ path: info.outputPath('task-job-links.png'), animations: 'disabled' })
  await rows.nth(1).getByRole('button', { name: '查看本次评分' }).click()
  const job = page.locator('.job-detail-drawer.ant-drawer-open')
  await expect(job).toContainText('评分当时的原文快照')
  await expect(job).toContainText('历史 Rust 岗位')
  await expect(job).toContainText(previous.job.description)
  await expect(job.locator('.detail-score-banner')).toContainText('94')
  await expect(job).not.toContainText('新的职位描述')
  expect(state.jobRequests[0]).toContain('match_id=past-match')
  await job.getByRole('button', { name: 'Close', exact: true }).click()
  await expect(events).toBeVisible()
  await expect(page.locator('vite-error-overlay')).toHaveCount(0)
  expect(errors).toEqual([])
})

test('旧记录明确查看当前职位，手机端任务级提取失败不伪装成某个岗位失败', async ({ page }, info) => {
  const state = await mockWorkspace(page)
  state.eventRows['task-score'] = [
    { id: 2, job_id: null, kind: 'profile_validation_failed', detail: { error: '第2条原文片段编号不存在' }, created_at: '2026-12-05T15:49:18' },
    { id: 1, job_id: 'job-0', job_title: state.jobs[0].job.title, job_company: state.jobs[0].job.company, job_url: state.jobs[0].job.url, kind: 'viewed', detail: { new: true }, created_at: '2026-12-05T15:48:18' },
  ]
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.locator('.task-table').getByRole('button', { name: '查看记录' }).first().click()
  const events = page.locator('.task-record-drawer.ant-drawer-open')
  await expect(events).toContainText('简历资料校验未通过')
  await expect(events).toContainText('任务级记录 · 不对应单个职位')
  await expect(events.getByRole('button', { name: '查看本次评分' })).toHaveCount(0)
  await events.getByRole('button', { name: '查看当前职位' }).click()
  const job = page.locator('.job-detail-drawer.ant-drawer-open')
  await expect(job).toContainText(state.jobs[0].job.title)
  expect(state.jobRequests[0]).not.toContain('match_id')
  await page.screenshot({ path: info.outputPath('task-job-mobile.png'), animations: 'disabled' })
})
