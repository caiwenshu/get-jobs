import { test, expect } from '@playwright/test'
import { mockWorkspace } from './fixtures'

test('运行任务只轮询进度数据，结束后刷新最终职位并停止轮询', async ({ page }, info) => {
  const state = await mockWorkspace(page)
  state.tasks[0].state = 'running'
  const counts: Record<string, number> = {}
  const errors: string[] = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('request', request => {
    const path = new URL(request.url()).pathname
    counts[path] = (counts[path] || 0) + 1
  })
  await page.clock.install()
  await page.goto('/')
  await expect(page).toHaveTitle(/Get Jobs|求职/i)
  await expect(page.getByRole('heading', { name: '求职工作台', exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: '停止任务', exact: true })).toBeEnabled()
  await page.clock.runFor(3200)
  await expect.poll(() => counts['/api/jobs']).toBe(2)
  expect(counts['/api/tasks']).toBe(2)
  expect(counts['/api/resumes']).toBe(1)
  expect(counts['/api/blacklists']).toBe(1)
  state.tasks[0].state = 'completed'
  state.tasks[0].details.progress.scored = 36
  await page.clock.runFor(3200)
  await expect(page.getByRole('button', { name: '停止任务', exact: true })).toHaveCount(0)
  const completed = counts['/api/tasks']
  await page.clock.runFor(6500)
  expect(counts['/api/tasks']).toBe(completed)
  expect(counts['/api/resumes']).toBe(1)
  expect(counts['/api/blacklists']).toBe(1)
  await expect(page.locator('vite-error-overlay')).toHaveCount(0)
  await page.screenshot({ path: info.outputPath('polling-completed.png') })
  expect(errors).toEqual([])
})

test('慢速进度读取不被下一轮中断或重复发起', async ({ page }) => {
  const state = await mockWorkspace(page)
  state.tasks[0].state = 'running'
  let taskRequests = 0
  page.on('request', request => { if (new URL(request.url()).pathname === '/api/tasks') taskRequests++ })
  await page.clock.install()
  await page.goto('/')
  await expect(page.getByRole('button', { name: '停止任务', exact: true })).toBeEnabled()
  let release!: () => void
  const blocked = new Promise<void>(resolve => { release = resolve })
  await page.route('**/api/jobs?*', async route => { await blocked; await route.fallback() })
  await page.clock.runFor(3200)
  await expect.poll(() => taskRequests).toBe(2)
  await page.clock.runFor(9500)
  expect(taskRequests).toBe(2)
  release()
  await expect(page.getByRole('button', { name: '停止任务', exact: true })).toBeEnabled()
})
