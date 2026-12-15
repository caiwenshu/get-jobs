import { test, expect, type Page } from '@playwright/test'
import { mockWorkspace } from './fixtures'

async function nav(page: Page, name: string) {
  await page
    .getByRole('navigation', { name: '主导航' })
    .getByRole('button', { name, exact: true })
    .click()
}
const drawer = (page: Page) => page.locator('dialog[open]')

test('配置页只读展示，账户编辑可取消且保留已保存值，保存后关闭抽屉', async ({
  page,
}, info) => {
  const state = await mockWorkspace(page)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto('/')
  await nav(page, 'Boss 账户')
  await expect(page.locator('#account-config-form')).toHaveCount(0)
  await expect(page.locator('.config-overview')).toContainText('我的 Boss 账户')
  await page.screenshot({
    path: info.outputPath('account-overview.png'),
    animations: 'disabled',
    fullPage: true,
  })
  const edit = page.getByRole('button', { name: '修改当前账户', exact: true })
  await edit.click()
  await expect(page.locator('#account-name')).toBeFocused()
  await page.locator('#account-name').fill('不会保存的名称')
  expect(state.accounts[0].name).toBe('我的 Boss 账户')
  await page.keyboard.press('Escape')
  await expect(drawer(page)).toBeVisible()
  await expect(
    drawer(page).getByRole('button', { name: '继续编辑', exact: true }),
  ).toBeFocused()
  await drawer(page)
    .getByRole('button', { name: '继续编辑', exact: true })
    .click()
  await expect(page.locator('#account-name')).toHaveValue('不会保存的名称')
  await drawer(page).getByRole('button', { name: '取消', exact: true }).click()
  await drawer(page)
    .getByRole('button', { name: '放弃修改', exact: true })
    .click()
  await expect(drawer(page)).toHaveCount(0)
  await expect(edit).toBeFocused()
  expect(state.accounts[0].name).toBe('我的 Boss 账户')
  await edit.click()
  await expect(page.locator('#account-name')).toHaveValue('我的 Boss 账户')
  await page.locator('#boss-max-jobs').fill('1')
  await page.screenshot({
    path: info.outputPath('account-editor.png'),
    animations: 'disabled',
  })
  await drawer(page)
    .getByRole('button', { name: '保存账户配置', exact: true })
    .click()
  await expect(drawer(page)).toHaveCount(0)
  await expect(page.locator('.config-overview')).toContainText('1 个职位')
  expect(state.accounts[0].config.max_jobs).toBe(1)
  await page
    .getByRole('button', { name: '添加账户', exact: true })
    .first()
    .click()
  await expect(page.locator('#account-name')).toHaveValue('')
  await drawer(page).getByRole('button', { name: '取消', exact: true }).click()
  await expect(drawer(page)).toHaveCount(0)
  expect(state.accounts).toHaveLength(2)
  expect(errors).toEqual([])
})

test('AI及规则展示已保存值，失败留在抽屉且保留草稿，取消不改配置', async ({
  page,
}, info) => {
  const state = await mockWorkspace(page)
  await page.goto('/')
  await nav(page, 'AI 与评分规则')
  await expect(page.locator('#ai-connection-form')).toHaveCount(0)
  await expect(page.locator('.config-overview')).toContainText('qwen-plus')
  await page.getByRole('button', { name: '修改 AI 配置', exact: true }).click()
  await expect(page.locator('#global-ai-url')).toBeFocused()
  await page.locator('#global-ai-model').fill('draft-model')
  await page.route(
    '**/api/settings/ai',
    (route) =>
      route.fulfill({
        status: 502,
        contentType: 'application/json',
        body: JSON.stringify({ error: '模拟保存失败，请重试' }),
      }),
    { times: 1 },
  )
  await drawer(page)
    .getByRole('button', { name: '保存 AI 配置', exact: true })
    .click()
  await expect(page.locator('#editor-error')).toContainText('模拟保存失败')
  await expect(page.locator('#editor-error')).toBeFocused()
  await expect(page.locator('#global-ai-model')).toHaveValue('draft-model')
  expect(state.ai.model).toBe('qwen-plus')
  await drawer(page)
    .getByRole('button', { name: '保存 AI 配置', exact: true })
    .click()
  await expect(drawer(page)).toHaveCount(0)
  await expect(page.locator('.config-overview')).toContainText('draft-model')
  await page.getByRole('button', { name: '评分策略', exact: true }).click()
  await expect(page.locator('#scoring-rules-form')).toHaveCount(0)
  await page.screenshot({
    path: info.outputPath('rules-overview.png'),
    animations: 'disabled',
  })
  await page.getByRole('button', { name: '修改评分规则', exact: true }).click()
  await page.locator('#global-rules-validity').fill('6')
  await drawer(page).getByRole('button', { name: '取消', exact: true }).click()
  await drawer(page)
    .getByRole('button', { name: '放弃修改', exact: true })
    .click()
  expect(state.rules.validity_months).toBe(12)
  await expect(page.locator('.config-overview')).toContainText('12 个月')
})

test('简历新增与修改独立，旧版保留；手机抽屉不溢出并可键盘取消', async ({
  page,
}, info) => {
  const state = await mockWorkspace(page)
  await page.goto('/')
  await nav(page, '我的简历')
  await expect(page.locator('#resume-editor-form')).toHaveCount(0)
  const original = structuredClone(state.resumes[0])
  await expect(page.locator('.resume-preview')).toContainText(original.content)
  await page.getByRole('button', { name: '新增简历', exact: true }).click()
  await expect(page.locator('#resume-content')).toHaveValue('')
  await page.keyboard.press('Escape')
  await expect(drawer(page)).toHaveCount(0)
  await page.getByRole('button', { name: '修改简历', exact: true }).click()
  await expect(page.locator('#resume-content')).toHaveValue(original.content)
  await page.locator('#resume-title').fill('简历修订版')
  await drawer(page)
    .getByRole('button', { name: '保存并启用简历', exact: true })
    .click()
  await expect(drawer(page)).toHaveCount(0)
  expect(state.resumes).toHaveLength(2)
  expect(state.resumes[1]).toEqual(original)
  await expect(page.locator('.resume-preview')).toContainText('简历修订版')
  await page.setViewportSize({ width: 390, height: 844 })
  await page.getByRole('button', { name: '修改简历', exact: true }).click()
  const box = await drawer(page).boundingBox()
  expect(box!.width).toBeLessThanOrEqual(390)
  expect(box!.x).toBeGreaterThanOrEqual(0)
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true)
  expect(
    await drawer(page).evaluate((el) => el.scrollWidth <= el.clientWidth),
  ).toBe(true)
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press('Tab')
    expect(
      await page.evaluate(
        // Native dialogs may move Tab focus to browser chrome, but never to the inert page.
        () => !document.querySelector('.app-shell')?.contains(document.activeElement),
      ),
    ).toBe(true)
  }
  await page.locator('#resume-title').focus()
  await page.screenshot({
    path: info.outputPath('resume-editor-mobile.png'),
    animations: 'disabled',
  })
  await page.keyboard.press('Escape')
  await expect(drawer(page)).toHaveCount(0)
  await page.locator('#current-account').selectOption('account-b')
  await expect(page.locator('.resume-preview')).toContainText('尚未保存简历')
  await page.locator('#current-account').selectOption('account-a')
  await expect(page.locator('.resume-preview')).toContainText('简历修订版')
})
