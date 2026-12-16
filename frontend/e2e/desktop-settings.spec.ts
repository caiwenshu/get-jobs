import { expect, test } from '@playwright/test'
import { mockWorkspace } from './fixtures'

test('工作台明确手动执行，打开页面不启动任务', async ({ page }) => {
  await mockWorkspace(page)
  const mutations: string[] = []
  page.on('request', req => { if (req.method() === 'POST') mutations.push(req.url()) })
  await page.goto('/')
  await expect(page.getByRole('heading', { name: '手动点击，分步执行' })).toBeVisible()
  await expect(page.locator('.usage-guidance')).toContainText('没有定时启动')
  await expect(page.locator('.usage-guidance')).not.toContainText('9:30')
  expect(mutations).toEqual([])
})

test('连接测试只锁定测试按钮，离开、取消和超时后可重新测试', async ({ page }) => {
  const state = await mockWorkspace(page)
  state.ai.timeout_seconds = 10
  await page.clock.install()
  let requests = 0
  await page.route('**/api/ai/test', async route => {
    requests++
    // Keep the first three requests pending until the page aborts them.
    if (requests === 4) await route.fulfill({ json: { ok: true } })
  })
  await page.goto('/')
  const nav = page.getByRole('navigation', { name: '主导航' })
  const settings = nav.getByRole('button', { name: 'AI 与评分规则', exact: true })
  const testButton = page.getByRole('button', { name: '测试已保存的连接', exact: true })
  await settings.click()
  await testButton.click()
  await expect.poll(() => requests).toBe(1)
  await expect(page.getByRole('button', { name: '正在测试连接…', exact: true })).toBeDisabled()
  await expect(page.getByRole('button', { name: '修改 AI 配置', exact: true })).toBeEnabled()

  await nav.getByRole('button', { name: '求职工作台', exact: true }).click()
  await expect(page.getByRole('button', { name: '开启职位采集', exact: true })).toBeEnabled()
  await expect(page.getByRole('button', { name: '开启批量评分', exact: true })).toBeEnabled()
  await settings.click()
  await testButton.click()
  await expect.poll(() => requests).toBe(2)
  await page.getByRole('button', { name: '取消连接测试', exact: true }).click()
  await expect(testButton).toBeEnabled()

  await testButton.click()
  await expect.poll(() => requests).toBe(3)
  await page.clock.fastForward(16_000)
  await expect(page.getByRole('alert').filter({ hasText: '等待连接测试结果超时' })).toBeVisible()
  await testButton.click()
  await expect(page.getByRole('status').filter({ hasText: '已保存的模型连接测试通过' })).toBeVisible()
  await expect(testButton).toBeEnabled()
})

test('桌面在同一表单保存连接与密钥，关闭后清空，业务备份可用', async ({ page }) => {
  await mockWorkspace(page)
  await page.route('**/api/bootstrap', route => route.fulfill({ json: { token: 'desktop-test', delivery_enabled: true, desktop: true } }))
  await page.route('**/api/desktop', route => route.fulfill({ json: { database: '/tmp/local-test/jobs.sqlite3', data_dir: '/tmp/local-test' } }))
  const saved: Record<string,unknown>[] = []
  await page.route('**/api/settings/ai', async route => {
    const { api_key, ...config } = route.request().postDataJSON()
    saved.push(route.request().postDataJSON())
    expect(route.request().headers()['x-app-token']).toBe('desktop-test')
    await route.fulfill({ json: { saved: true, ai: { ...config, has_api_key: true }, key_configured: true } })
  })
  await page.route('**/api/desktop/backup', route => route.fulfill({ json: { path: '/tmp/local-test/backups/test.sqlite3', note: '包含AI密钥，仅供本人恢复。' } }))
  await page.goto('/')
  await page.getByRole('navigation', { name: '主导航' }).getByRole('button', { name: 'AI 与评分规则', exact: true }).click()
  await expect(page.getByText('/tmp/local-test/jobs.sqlite3', { exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: '配置 API Key', exact: true })).toHaveCount(0)
  await page.getByRole('button', { name: '修改 AI 配置', exact: true }).click()
  await page.locator('#global-ai-model').fill('saved-model')
  await page.locator('#global-ai-key').fill('synthetic-key')
  await expect(page.locator('#global-ai-key')).toHaveAttribute('type','password')
  await page.getByRole('button', { name: '显示密钥', exact: true }).click()
  await expect(page.locator('#global-ai-key')).toHaveAttribute('type','text')
  await page.getByRole('button', { name: '保存 AI 配置', exact: true }).click()
  await expect(page.locator('dialog[open]')).toHaveCount(0)
  expect(saved).toHaveLength(1)
  expect(saved[0]).toMatchObject({model:'saved-model',api_key:'synthetic-key'})
  await page.getByRole('button', { name: '修改 AI 配置', exact: true }).click()
  await expect(page.locator('#global-ai-key')).toHaveValue('')
  await expect(page.locator('#global-ai-key')).toHaveAttribute('type','password')
  await expect(page.locator('#global-ai-key-help')).toContainText('留空保留原值')
  await page.locator('dialog[open]').getByRole('button', { name: '取消', exact: true }).click()
  await page.getByRole('button', { name: '备份业务数据', exact: true }).click()
  await expect(page.getByRole('status').filter({ hasText: '备份已保存' })).toContainText('/tmp/local-test/backups/test.sqlite3')
})

test('Web 密钥与连接一次保存，失败保留草稿，取消清空密钥', async ({ page }) => {
  const state = await mockWorkspace(page)
  let failed = true, calls = 0
  await page.route('**/api/settings/ai', async route => {
    calls++
    if (failed) return route.fulfill({status:400,json:{error:'模拟数据库保存失败'}})
    const {api_key,...config} = route.request().postDataJSON()
    expect(api_key).toBe('synthetic-web-secret')
    return route.fulfill({json:{saved:true,ai:{...config,has_api_key:true},key_configured:true}})
  })
  await page.goto('/')
  await page.getByRole('navigation', {name:'主导航'}).getByRole('button',{name:'AI 与评分规则',exact:true}).click()
  await expect(page.getByRole('button',{name:'备份业务数据'})).toHaveCount(0)
  await page.getByRole('button',{name:'修改 AI 配置',exact:true}).click()
  await page.locator('#global-ai-key').fill('synthetic-web-secret')
  await page.getByRole('button',{name:'保存 AI 配置',exact:true}).click()
  await expect(page.locator('#editor-error')).toBeFocused()
  await expect(page.locator('#global-ai-key')).toHaveValue('synthetic-web-secret')
  expect(state.ai).not.toHaveProperty('api_key')
  failed=false
  await page.getByRole('button',{name:'保存 AI 配置',exact:true}).click()
  await expect(page.locator('dialog[open]')).toHaveCount(0)
  await page.getByRole('button',{name:'修改 AI 配置',exact:true}).click()
  await expect(page.locator('#global-ai-key')).toHaveValue('')
  await page.locator('#global-ai-key').fill('discarded-secret')
  await page.locator('dialog[open]').getByRole('button',{name:'取消',exact:true}).click()
  await page.getByRole('button',{name:'放弃修改',exact:true}).click()
  await page.getByRole('button',{name:'修改 AI 配置',exact:true}).click()
  await expect(page.locator('#global-ai-key')).toHaveValue('')
  expect(calls).toBe(2)
})

test('全局密钥已保存时仍显示缺少独立密钥的账户', async ({ page }) => {
  const state = await mockWorkspace(page)
  state.accounts[0].config.ai_override = { ...state.ai, model: 'account-model', has_api_key: false }
  await page.goto('/')
  await expect(page.getByText('account-model · API Key 待配置')).toBeVisible()
  await page.getByRole('navigation', { name: '主导航' }).getByRole('button', { name: 'AI 与评分规则', exact: true }).click()
  await expect(page.getByText('已保存，不回显', { exact: true })).toBeVisible()
  await expect(page.getByText('当前账户使用独立 AI · account-model。')).toBeVisible()
  await page.getByRole('button', { name: '修改账户 AI 配置', exact: true }).click()
  await expect(page.getByRole('checkbox', { name: '单独配置 AI', exact: true })).toBeChecked()
  await expect(page.locator('#account-ai-key')).toBeVisible()
})

test('账户独立 AI 在账户表单保存密钥，不修改全局配置', async ({ page }) => {
  const state = await mockWorkspace(page)
  const global = structuredClone(state.ai)
  await page.goto('/')
  await page.getByRole('navigation',{name:'主导航'}).getByRole('button',{name:'Boss 账户',exact:true}).click()
  await page.getByRole('button',{name:'修改当前账户',exact:true}).click()
  await page.getByRole('checkbox',{name:'单独配置 AI',exact:true}).check()
  await expect(page.locator('#account-ai-key-help')).toContainText('首次使用')
  await page.locator('#account-ai-key').fill('synthetic-account-secret')
  const posted = page.waitForRequest(req=>req.url().endsWith('/api/accounts/account-a') && req.method()==='PUT')
  await page.getByRole('button',{name:'保存账户配置',exact:true}).click()
  expect((await posted).postDataJSON().config.ai_override.api_key).toBe('synthetic-account-secret')
  await expect(page.locator('dialog[open]')).toHaveCount(0)
  expect(state.ai).toEqual(global)
  expect(state.accounts[0].config.ai_override).not.toHaveProperty('api_key')
  await page.getByRole('button',{name:'修改当前账户',exact:true}).click()
  await expect(page.locator('#account-ai-key')).toHaveValue('')
  await expect(page.locator('#account-ai-key-help')).toContainText('留空保留原值')
})

test('诊断导出支持键盘、取消、保存失败后重试，且不提交业务数据', async ({ page }) => {
  await mockWorkspace(page)
  await page.route('**/api/bootstrap', route => route.fulfill({ json: { token: 'desktop-test', delivery_enabled: true, desktop: true } }))
  await page.route('**/api/desktop', route => route.fulfill({ json: { database: '/tmp/local-test/jobs.sqlite3', data_dir: '/tmp/local-test', diagnostics_available: true } }))
  let count = 0
  let release: (() => void) | undefined
  await page.route('**/api/desktop/diagnostics/export', async route => {
    expect(route.request().method()).toBe('POST')
    expect(route.request().headers()['x-app-token']).toBe('desktop-test')
    expect(route.request().postData()).toBeNull()
    count++
    if (count === 1) {
      await new Promise<void>(resolve => { release = resolve })
      await route.fulfill({ json: { saved: false, cancelled: true, event_count: 4, truncated: false } })
    } else if (count === 2) {
      await route.fulfill({ status: 400, json: { error: '无法保存诊断文件；请选择其他文件名' } })
    } else {
      await route.fulfill({ json: { saved: true, cancelled: false, path: '/tmp/shared/diagnostics.json', event_count: 5000, truncated: true } })
    }
  })
  await page.goto('/')
  await page.getByRole('navigation', { name: '主导航' }).getByRole('button', { name: 'AI 与评分规则', exact: true }).click()
  const button = page.getByRole('button', { name: '导出诊断文件', exact: true })
  await button.focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('button', { name: '正在选择位置或保存…', exact: true })).toBeDisabled()
  await expect.poll(() => Boolean(release)).toBe(true)
  release!()
  await expect(page.locator('#diagnostic-status')).toHaveText('已取消导出，未保存文件。')
  await button.click()
  await expect(page.locator('#diagnostic-error')).toBeFocused()
  await expect(page.locator('#diagnostic-error')).toContainText('请选择其他文件名')
  await expect(button).toBeEnabled()
  await button.click()
  await expect(page.locator('#diagnostic-status')).toContainText('/tmp/shared/diagnostics.json')
  await expect(page.locator('#diagnostic-status')).toContainText('5000')
  await expect(page.locator('#diagnostic-status')).toContainText('仅保留最新记录')
  await expect(page.locator('#diagnostic-error')).toHaveCount(0)
  expect(count).toBe(3)
})
