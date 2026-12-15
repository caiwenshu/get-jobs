import { test, expect } from '@playwright/test'
import { mockWorkspace } from './fixtures'

test('安全校验暂停、显示窗口、拒绝未恢复页面、继续与停止', async ({ page }) => {
  const state = await mockWorkspace(page)
  const errors: string[] = []
  const consoleIssues: string[] = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('console', message => { if (['error', 'warning'].includes(message.type())) consoleIssues.push(message.text()) })
  const task: any = {
    id: 'task-verify', account_id: 'account-a', kind: 'collect',
    state: 'waiting_verification', created_at: '2026-12-04T07:00:00',
    details: { progress: { total: 3, saved: 3 }, verification: {
      message: '请在同一账户窗口处理平台校验，并手动搜索“Rust”；看到职位列表后点击“检查并继续”。',
    } },
  }
  state.tasks.unshift(task)
  let ready = false, focused = 0, continued = 0
  await page.route('**/api/tasks/task-verify/**', async route => {
    const path = new URL(route.request().url()).pathname
    if (path.endsWith('/browser/focus')) {
      focused++
      await route.fulfill({ json: { status: 'ok' } })
    } else if (path.endsWith('/continue')) {
      continued++
      if (!ready) {
        task.details.verification.last_error = '尚未回到职位搜索列表；首页不能继续'
        await route.fulfill({ status: 400, json: { code: 'INVALID_ARGUMENT', error: task.details.verification.last_error } })
      } else {
        task.state = 'running'
        task.details.verification = null
        await route.fulfill({ json: { status: 'ok' } })
      }
    } else await route.fallback()
  })
  await page.goto('/')
  expect(new URL(page.url()).pathname).toBe('/')
  await expect(page).toHaveTitle(/求职|Jobs|岗位|Get/i)
  await expect(page.getByRole('heading', { name: '求职工作台', exact: true })).toBeVisible()
  await expect(page.locator('vite-error-overlay')).toHaveCount(0)
  const callout = page.locator('.verification-callout').filter({ hasText: 'Boss 要求安全校验' })
  await expect(callout).toBeVisible()
  await expect(page.getByRole('button', { name: '开启职位采集', exact: true })).toBeDisabled()
  await page.getByRole('button', { name: '显示账户窗口', exact: true }).click()
  await expect.poll(() => focused).toBe(1)
  await page.getByRole('button', { name: '检查并继续', exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('首页不能继续')
  await expect(callout).toBeVisible()
  expect(task.details.progress.saved).toBe(3)
  await page.screenshot({ path: '/private/tmp/get-jobs-verification-desktop.png', fullPage: false })
  await page.setViewportSize({ width: 390, height: 844 })
  await expect(callout).toBeVisible()
  await expect(page.getByRole('button', { name: '检查并继续', exact: true })).toBeVisible()
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
  await page.screenshot({ path: '/private/tmp/get-jobs-verification-mobile.png', fullPage: true })
  ready = true
  await page.getByRole('button', { name: '检查并继续', exact: true }).click()
  await expect(callout).toHaveCount(0)
  await expect.poll(() => task.state).toBe('running')
  expect(task.details.progress.saved).toBe(3)
  expect(continued).toBe(2)
  await page.getByRole('button', { name: '停止任务', exact: true }).click()
  await expect(page.getByRole('button', { name: '开启职位采集', exact: true })).toBeEnabled()
  expect(errors).toEqual([])
  // 未恢复页面的400是本用例主动模拟的业务拒绝，其余控制台告警均视为回归。
  expect(consoleIssues.filter(message => !/^Failed to load resource: the server responded with a status of 400/.test(message))).toEqual([])
})

test('等待验证仍可停止，切换账户不显示其他账户的处理入口', async ({ page }) => {
  const state = await mockWorkspace(page)
  state.tasks.unshift({ id: 'task-wait', account_id: 'account-a', kind: 'collect', state: 'waiting_verification', created_at: '2026-12-04T07:00:00', details: { verification: { message: '请处理当前账户窗口' } } } as any)
  await page.goto('/')
  await expect(page.getByRole('button', { name: '停止任务', exact: true })).toBeVisible()
  await page.locator('#current-account').selectOption('account-b')
  await expect(page.getByRole('button', { name: '检查并继续', exact: true })).toHaveCount(0)
  await page.locator('#current-account').selectOption('account-a')
  await page.getByRole('button', { name: '停止任务', exact: true }).click()
  await expect(page.getByRole('button', { name: '检查并继续', exact: true })).toHaveCount(0)
  await expect(page.getByRole('button', { name: '开启职位采集', exact: true })).toBeEnabled()
})
