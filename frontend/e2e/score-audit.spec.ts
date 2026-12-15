import { test, expect } from '@playwright/test'
import { mockScoreAudit } from './score-audit-fixtures'

async function navigate(page: any) {
  await page
    .getByRole('navigation', { name: '主导航' })
    .getByRole('button', { name: '评分审计', exact: true })
    .click()
  await expect(
    page.getByRole('heading', { name: /每个分数，都有来处/ }),
  ).toBeVisible()
}
test('逐条核查输入输出与证据，仅保存核查标记且不覆盖评分或触发AI', async ({
  page,
}, info) => {
  const state = await mockScoreAudit(page),
    errors: string[] = [],
    postTasks: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  page.on('request', (req) => {
    if (req.method() === 'POST' && new URL(req.url()).pathname === '/api/tasks')
      postTasks.push(req.url())
  })
  await page.goto('/')
  await navigate(page)
  const row = page.locator('.audit-table tbody tr').first()
  await expect(row).toContainText('Rust 后端开发工程师')
  await row.getByRole('button', { name: '审计评分', exact: true }).click()
  const drawer = page.locator('.score-audit-drawer.ant-drawer-open')
  await expect(drawer.locator('.audit-detail-score')).toContainText('94')
  await expect(drawer).toContainText('工作技能')
  await drawer.getByRole('tab', { name: '当时输入', exact: true }).click()
  await expect(drawer).toContainText('五年后端开发经验，熟悉 Rust、MySQL。')
  await drawer.getByRole('tab', { name: '原始交互', exact: true }).click()
  await expect(drawer).toContainText('call-0')
  await expect(drawer).toContainText('deepseek-flash')
  await expect(drawer).toContainText('1234')
  await expect(drawer).toContainText('"stream": false')
  await drawer.getByRole('tab', { name: '提示词快照', exact: true }).click()
  await expect(drawer).toContainText('default-hash')
  await expect(drawer.getByLabel('期望分数', { exact: true })).toHaveCount(0)
  await expect(drawer.locator('#audit-review-note')).toHaveCount(0)
  await drawer
    .getByRole('checkbox', { name: '已人工核查', exact: true })
    .check()
  await drawer
    .getByRole('button', { name: '保存核查标记', exact: true })
    .click()
  await expect(
    drawer.getByRole('checkbox', { name: '已人工核查', exact: true }),
  ).toBeChecked()
  expect(state.savedReviews[0]).toEqual({
    account_id: 'account-a',
    reviewed: true,
  })
  expect(state.records['account-a']![0].audit.score).toBe(94)
  expect(postTasks).toEqual([])
  await drawer
    .locator('.audit-review-form')
    .screenshot({
      path: info.outputPath('review-flag-desktop.png'),
      animations: 'disabled',
    })
  await drawer.getByRole('tab', { name: '评分与依据', exact: true }).click()
  await drawer.locator('.ant-drawer-body').evaluate((el) => el.scrollTo(0, 0))
  await page.screenshot({
    path: info.outputPath('audit-detail-desktop.png'),
    animations: 'disabled',
  })
  await drawer.getByRole('button', { name: 'Close', exact: true }).click()
  await expect(row).toContainText('已核查')
  await expect(row).not.toContainText('期望')
  await page
    .getByRole('combobox', { name: '人工核查', exact: true })
    .selectOption('checked')
  await expect(
    page.getByText('共 1 条 · 每页 20 条', { exact: true }),
  ).toBeVisible()
  await row.getByRole('button', { name: '审计评分', exact: true }).click()
  await drawer
    .getByRole('checkbox', { name: '已人工核查', exact: true })
    .uncheck()
  await drawer.getByRole('button', { name: 'Close', exact: true }).click()
  await expect(row).toContainText('已核查')
  await row.getByRole('button', { name: '审计评分', exact: true }).click()
  await expect(
    drawer.getByRole('checkbox', { name: '已人工核查', exact: true }),
  ).toBeChecked()
  await drawer
    .getByRole('checkbox', { name: '已人工核查', exact: true })
    .uncheck()
  await drawer
    .getByRole('button', { name: '保存核查标记', exact: true })
    .click()
  await expect(drawer.getByRole('status')).toContainText('已恢复为未核查')
  expect(state.savedReviews[1]).toEqual({
    account_id: 'account-a',
    reviewed: false,
  })
  await drawer.getByRole('button', { name: 'Close', exact: true }).click()
  await expect(
    page.getByText('共 0 条 · 每页 20 条', { exact: true }),
  ).toBeVisible()
  await expect(page.locator('.audit-empty')).toBeVisible()
  expect(errors).toEqual([])
})

test('提示词保存新版本并可回滚，历史快照保持不变', async ({ page }, info) => {
  const state = await mockScoreAudit(page)
  await page.goto('/')
  await navigate(page)
  await page.getByRole('tab', { name: '提示词版本', exact: true }).click()
  await page.getByLabel('新版本名称', { exact: true }).fill('职责规则校准 A')
  const original = state.records['account-a']![0].call.prompt_content
  await page
    .getByLabel('评分规则提示词', { exact: true })
    .fill(`${original}\n必须区分参与和负责，不应因关键词多而抬分。`)
  await page
    .getByRole('button', { name: '保存并启用新版本', exact: true })
    .click()
  await expect(page.getByRole('status')).toContainText('新版本已启用')
  expect(state.versions['account-a']).toHaveLength(1)
  await page.getByLabel('新版本名称', { exact: true }).fill('职责规则校准 B')
  await page
    .getByLabel('评分规则提示词', { exact: true })
    .fill(`${original}\n优先比较工作任务及项目成果。`)
  await page
    .getByRole('button', { name: '保存并启用新版本', exact: true })
    .click()
  await expect.poll(() => state.versions['account-a']!.length).toBe(2)
  const first = page
    .locator('.audit-version')
    .filter({ hasText: '职责规则校准 A' })
  await first.getByRole('button', { name: '启用此版本', exact: true }).click()
  await expect(first).toContainText('当前启用')
  await page.evaluate(() => window.scrollTo(0, 0))
  await page.screenshot({
    path: info.outputPath('audit-prompts-desktop.png'),
    animations: 'disabled',
  })
  await page.getByRole('tab', { name: '逐条审计', exact: true }).click()
  await page
    .locator('.audit-table tbody tr')
    .first()
    .getByRole('button', { name: '审计评分', exact: true })
    .click()
  const drawer = page.locator('.score-audit-drawer.ant-drawer-open')
  await drawer.getByRole('tab', { name: '提示词快照', exact: true }).click()
  await expect(drawer.locator('.audit-pre').first()).toHaveText(original)
  await expect(drawer).not.toContainText('职责规则校准 B')
})

test('过滤分页、失败和历史记录可审计，手机端无页面横向溢出', async ({
  page,
}, info) => {
  await mockScoreAudit(page)
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.getByRole('button', { name: '打开导航', exact: true }).click()
  await page
    .getByRole('navigation', { name: '主导航' })
    .getByRole('button', { name: '评分审计', exact: true })
    .last()
    .click()
  await expect(page.locator('.audit-table tbody tr')).toHaveCount(20)
  await page.getByRole('button', { name: '下一页', exact: true }).click()
  await expect(page.locator('.audit-table tbody tr')).toHaveCount(3)
  await page.getByRole('combobox', { name: '执行结果' }).selectOption('failed')
  await expect(page.locator('.audit-table tbody tr')).toHaveCount(1)
  await page.getByRole('button', { name: '审计评分', exact: true }).click()
  const drawer = page.locator('.score-audit-drawer.ant-drawer-open')
  await expect(drawer).toContainText('JD 引文缺失或不存在')
  await page.screenshot({
    path: info.outputPath('audit-failure-mobile.png'),
    animations: 'disabled',
  })
  const bounds = await drawer
    .locator('.ant-drawer-content-wrapper')
    .boundingBox()
  expect(bounds!.width).toBeLessThanOrEqual(390)
  expect(bounds!.x).toBeGreaterThanOrEqual(-1)
  expect(
    await drawer
      .locator('.ant-drawer-body')
      .evaluate((el) => el.scrollWidth <= el.clientWidth),
  ).toBe(true)
  const checked = drawer.getByRole('checkbox', {
    name: '已人工核查',
    exact: true,
  })
  await checked.focus()
  await page.keyboard.press('Space')
  await expect(checked).toBeChecked()
  await drawer
    .getByRole('button', { name: '保存核查标记', exact: true })
    .click()
  await expect(drawer.getByRole('status')).toContainText('已标记人工核查')
  await drawer
    .locator('.audit-review-form')
    .screenshot({
      path: info.outputPath('review-flag-mobile.png'),
      animations: 'disabled',
    })
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true)
  await drawer.getByRole('button', { name: 'Close', exact: true }).click()
  await page.getByRole('combobox', { name: '执行结果' }).selectOption('')
  await page.getByLabel('职位或公司').fill('历史评分')
  await page.getByRole('button', { name: '查询', exact: true }).click()
  await page.getByRole('button', { name: '审计评分', exact: true }).click()
  await expect(drawer).toContainText('历史记录未保存原始 AI 请求')
  await drawer.getByRole('tab', { name: '原始交互', exact: true }).click()
  await expect(drawer).toContainText('未记录')
})

test('账户切换取消旧详情，版本与审计不串账户', async ({ page }) => {
  const state = await mockScoreAudit(page)
  await page.goto('/')
  await navigate(page)
  let release!: () => void
  const blocked = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route(
    '**/api/score-audits/**account_id=account-a',
    async (route) => {
      await blocked
      await route.fallback().catch(() => {})
    },
  )
  const requested = page.waitForRequest(
    (req) =>
      req.url().includes('/api/score-audits/') &&
      req.url().includes('account_id=account-a'),
  )
  await page
    .locator('.audit-table tbody tr')
    .first()
    .getByRole('button', { name: '审计评分', exact: true })
    .click()
  await requested
  await page
    .getByRole('combobox', { name: '当前账户', exact: true })
    .selectOption('account-b')
  await expect(page.locator('.audit-table')).toContainText('备用账户独立评分')
  release()
  await page.getByRole('button', { name: '审计评分', exact: true }).click()
  const drawer = page.locator('.score-audit-drawer.ant-drawer-open')
  await expect(drawer.locator('.audit-detail-heading')).toContainText(
    '备用账户独立评分',
  )
  await drawer.getByRole('button', { name: 'Close', exact: true }).click()
  await page.getByRole('tab', { name: '提示词版本', exact: true }).click()
  await page.getByLabel('新版本名称', { exact: true }).fill('备用账户校准')
  await page
    .getByRole('button', { name: '保存并启用新版本', exact: true })
    .click()
  await expect.poll(() => state.versions['account-b']!.length).toBe(1)
  expect(state.versions['account-a']).toHaveLength(0)
})

test('职位详情可直达对应评分审计', async ({ page }) => {
  await mockScoreAudit(page)
  await page.goto('/')
  await page
    .getByRole('navigation', { name: '主导航' })
    .getByRole('button', { name: '职位与评分', exact: true })
    .click()
  await page
    .getByRole('button', { name: '查看详情', exact: true })
    .first()
    .click()
  const job = page.locator('.job-detail-drawer.ant-drawer-open')
  await job.getByRole('button', { name: '审计这次评分', exact: true }).click()
  const drawer = page.locator('.score-audit-drawer.ant-drawer-open')
  await expect(drawer.locator('.audit-detail-heading')).toContainText(
    'Rust 后端开发工程师',
  )
})

test('缺少审计表时显示手动升级指引', async ({ page }) => {
  await mockScoreAudit(page)
  for (const pattern of ['**/api/score-audits?*', '**/api/ai/prompts?*'])
    await page.route(pattern, (route) =>
      route.fulfill({
        status: 400,
        json: {
          error:
            '评分审计表尚未就绪；请先手动执行backend/sql/upgrade_score_audit.sql',
        },
      }),
    )
  await page.goto('/')
  await navigate(page)
  await expect(
    page.locator('.score-audit-page').getByRole('alert'),
  ).toContainText('upgrade_score_audit.sql')
})
