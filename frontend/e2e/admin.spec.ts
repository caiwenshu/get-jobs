import { test, expect } from '@playwright/test'
import { mockWorkspace } from './fixtures'

async function nav(page: any, name: string) {
  await page
    .getByRole('navigation', { name: '主导航' })
    .getByRole('button', { name, exact: true })
    .click()
}

test('工作台、启停、职位分页与可读评分依据', async ({ page }, testInfo) => {
  await mockWorkspace(page)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto('/')
  await expect(
    page.getByRole('heading', { name: '求职工作台', exact: true }),
  ).toBeVisible()
  await expect(
    page.getByRole('button', { name: '前往职位投递', exact: true }),
  ).toBeEnabled()
  await expect(
    page.getByRole('button', { name: '开启职位采集', exact: true }),
  ).toBeEnabled()
  await expect(page.getByRole('region',{name:'今日概况'}).locator('.metric-card').first()).toContainText('48')
  await page.screenshot({
    path: testInfo.outputPath('ui-workbench.png'),
    fullPage: true,
  })
  await page.getByRole('button', { name: '开启职位采集', exact: true }).click()
  await expect(
    page.getByRole('button', { name: '停止任务', exact: true }),
  ).toBeEnabled()
  await page.getByRole('button', { name: '停止任务', exact: true }).click()
  await expect(
    page.getByRole('button', { name: '开启职位采集', exact: true }),
  ).toBeEnabled()
  await nav(page, 'Boss 账户')
  await page
    .locator('.platform-switch')
    .getByRole('button', { name: '职位与评分', exact: true })
    .click()
  await expect(
    page
      .locator('.platform-switch')
      .getByRole('button', { name: '职位与评分', exact: true }),
  ).toHaveAttribute('aria-pressed', 'true')
  await expect(page.locator('.pagination')).toContainText('1 / 2')
  await page.getByRole('button', { name: '下一页' }).click()
  await expect(page.locator('.pagination')).toContainText('2 / 2')
  await page.locator('#job-filter').selectOption('eligible')
  await expect(page.locator('.pagination')).toContainText('1 / 1')
  await page
    .getByRole('button', { name: '查看详情', exact: true })
    .first()
    .click()
  await expect(
    page.getByRole('heading', { name: '个性化问候草稿', exact: true }),
  ).toBeVisible()
  await page.locator('.evidence-row summary').first().click()
  await expect(
    page.getByText('简历依据', { exact: true }).first(),
  ).toBeVisible()
  await expect(
    page.getByText('需要进一步了解业务领域及团队的具体技术方案。'),
  ).toBeVisible()
  await page.screenshot({
    path: testInfo.outputPath('ui-matching.png'),
    fullPage: true,
  })
  expect(errors).toEqual([])
})

test('账户用表单编辑，独立AI和评分规则按类型保存', async ({
  page,
}, testInfo) => {
  const state = await mockWorkspace(page)
  await page.goto('/')
  await expect(page.locator('#current-account')).toHaveValue('account-a')
  await page
    .getByRole('button', { name: '添加账户', exact: true })
    .first()
    .click()
  await expect(page.locator('#boss-config')).toHaveCount(0)
  await expect(page.locator('textarea')).toHaveCount(0)
  await expect(page.getByRole('dialog', { name: '新增 Boss 账户' })).toBeVisible()
  await page.locator('#account-name').fill('Rust 求职专用账户')
  await expect(page.locator('#boss-city-code')).toHaveCount(0)
  await page.locator('#boss-city').selectOption('')
  await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
  await expect(page.locator('#boss-city')).toBeFocused()
  await expect(page.locator('#boss-city')).toHaveAttribute(
    'aria-invalid',
    'true',
  )
  await page.locator('#boss-city-search').fill('杭州')
  await page.locator('#boss-city').selectOption({ label: '杭州' })
  await page.locator('#boss-keyword').fill('分布式系统')
  await page.locator('#boss-keyword').press('Enter')
  await expect(page.locator('.keyword-list')).toContainText('分布式系统')
  await page.locator('#boss-max-jobs').fill('42')
  await page.getByLabel('期望薪资待遇', { exact: true }).selectOption({ label: '20-50K' })
  await page.locator('#boss-delay-max').fill('12')
  await page.locator('#account-own-ai').check()
  await page.locator('#account-ai-model').fill('account-specific-model')
  await page.locator('#account-own-rules').check()
  await page.locator('#account-rules-validity').fill('6')
  await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
  await expect(page.getByText('账户配置已保存', { exact: true })).toBeVisible()
  const saved = state.accounts.find((a) => a.name === 'Rust 求职专用账户')
  await expect(
    page.getByRole('button', { name: '扫码登录', exact: true }),
  ).toBeEnabled()
  expect(saved.config).toMatchObject({
    city_code: '101210100',
    max_jobs: 42,
    salary_min_yuan: 20000,
    salary_max_yuan: 50000,
    delay_max_seconds: 12,
    ai_override: { model: 'account-specific-model' },
    rules_override: { validity_months: 6 },
  })
  expect(saved.config.keywords).toContain('分布式系统')
  expect(state.ai.model).toBe('qwen-plus')
  expect(state.rules.validity_months).toBe(12)
  await page.screenshot({
    path: testInfo.outputPath('ui-account.png'),
    fullPage: true,
  })
  await nav(page, '职位与评分')
  await expect(page.getByText('还没有符合条件的职位')).toBeVisible()
})

test('Boss薪资单选保留旧范围、取消不保存、账户隔离及排除原因展示', async ({ page }, testInfo) => {
  const state = await mockWorkspace(page)
  state.accounts[0].config.salary_min_yuan = 25000
  state.accounts[0].config.salary_max_yuan = 45000
  const errors: string[] = []
  page.on('pageerror', e => errors.push(e.message))
  page.on('console', m => { if (['error', 'warning'].includes(m.type())) errors.push(m.text()) })
  state.jobs[0].eligible_preview = false
  state.jobs[0].job.salary = '60-70K'
  state.jobs[0].salary_filter = {
    status: 'excluded',
    monthly: { min_yuan: 60000, max_yuan: 70000 },
    reason: '岗位月薪60000～70000元与期望范围20000～50000元无交集',
  }
  state.jobs[1].eligible_preview = false
  state.jobs[1].job.salary = '面议'
  state.jobs[1].salary_filter = {
    status: 'unknown',
    monthly: null,
    reason: '无法确认人民币月薪，需人工核对；当前不参与评分和候选',
  }
  state.jobs[2].job.salary = '30-50K'
  state.jobs[2].salary_filter = { status: 'matched', monthly: { min_yuan: 30000, max_yuan: 50000 }, reason: null }
  await page.goto('/')
  await expect(page).toHaveTitle(/Get Jobs|求职/i)
  await nav(page, 'Boss 账户')
  await expect(page.locator('.config-overview')).toContainText('25,000～45,000 元/月（原自定义范围）')
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  const salary = page.getByLabel('期望薪资待遇', { exact: true })
  await expect(salary).toHaveValue('saved-range')
  await expect(page.locator('#boss-salary-min, #boss-salary-max')).toHaveCount(0)
  await expect(page.locator('#boss-salary-help')).toContainText('原自定义范围已保留')
  // Saving other fields never converts a custom range into a broader native band.
  await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
  await expect(page.getByText('账户配置已保存', { exact: true })).toBeVisible()
  expect(state.accounts[0].config.salary_min_yuan).toBe(25000)
  expect(state.accounts[0].config.salary_max_yuan).toBe(45000)
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  await salary.selectOption({ label: '20-50K' })
  expect(state.accounts[0].config.salary_min_yuan).toBe(25000)
  await page.getByRole('button', { name: '取消', exact: true }).click()
  await page.getByRole('button', { name: '放弃修改', exact: true }).click()
  expect(state.accounts[0].config.salary_max_yuan).toBe(45000)
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  await expect(salary).toHaveValue('saved-range')
  await salary.selectOption({ label: '20-50K' })
  await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
  await expect(page.getByText('账户配置已保存', { exact: true })).toBeVisible()
  expect(state.accounts[0].config.salary_min_yuan).toBe(20000)
  expect(state.accounts[0].config.salary_max_yuan).toBe(50000)
  await expect(page.locator('.config-overview')).toContainText('20-50K')
  await page.locator('#current-account').selectOption('account-b')
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  await expect(salary).toHaveValue('any')
  await page.getByRole('button', { name: '取消', exact: true }).click()
  await page.locator('#current-account').selectOption('account-a')
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  await expect(salary).toHaveValue('20-50k')
  await salary.selectOption({ label: '不限' })
  await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
  await expect(page.getByText('账户配置已保存', { exact: true })).toBeVisible()
  expect(state.accounts[0].config.salary_min_yuan).toBeNull()
  expect(state.accounts[0].config.salary_max_yuan).toBeNull()
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  await salary.selectOption({ label: '20-50K' })
  await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
  await expect(page.getByText('账户配置已保存', { exact: true })).toBeVisible()
  await nav(page, '职位与评分')
  const overlapping = page.locator('.job-table tbody tr').filter({ has: page.locator('.salary', { hasText: '30-50K' }) })
  await expect(overlapping).toContainText('高匹配')
  await expect(overlapping).not.toContainText('月薪不符')
  await expect(page.locator('vite-error-overlay')).toHaveCount(0)
  await page.screenshot({ path: testInfo.outputPath('salary-overlap.png'), fullPage: false, animations: 'disabled' })
  await page.locator('#job-filter').selectOption('salary')
  await expect(page.locator('.filter-count')).toContainText('2 个职位')
  await expect(page.getByText('月薪不符', { exact: true })).toBeVisible()
  await expect(page.getByText('月薪待确认', { exact: true })).toBeVisible()
  await page
    .getByRole('button', { name: '查看详情', exact: true })
    .first()
    .click()
  await expect(page.locator('.detail-drawer')).toContainText(
    '与期望范围20000～50000元无交集',
  )
  expect(errors).toEqual([])
})

test('七个Boss薪资档位正确保存与回显，开放区间和手机选择框可用', async ({ page }, info) => {
  const state = await mockWorkspace(page)
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.getByRole('button', { name: '打开导航', exact: true }).click()
  await nav(page, 'Boss 账户')
  const expected = [
    ['不限', null, null], ['3K以下', null, 3000], ['3-5K', 3000, 5000],
    ['5-10K', 5000, 10000], ['10-20K', 10000, 20000],
    ['20-50K', 20000, 50000], ['50K以上', 50000, null],
  ] as const
  for (const [label, min, max] of expected) {
    await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
    const salary = page.getByLabel('期望薪资待遇', { exact: true })
    await expect(salary.locator('option')).toHaveText(expected.map(([name]) => name))
    await salary.selectOption({ label })
    await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
    await expect(page.locator('dialog[open]')).toHaveCount(0)
    expect(state.accounts[0].config.salary_min_yuan).toBe(min)
    expect(state.accounts[0].config.salary_max_yuan).toBe(max)
    await expect(page.locator('.config-overview')).toContainText(label)
  }
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  const salary = page.getByLabel('期望薪资待遇', { exact: true })
  await expect(salary).toHaveValue('over-50k')
  await salary.focus()
  await expect(salary).toBeFocused()
  await salary.press('Tab')
  await expect(page.locator('#boss-max-jobs')).toBeFocused()
  // Let Playwright select the native OS option; Tab above checks actual keyboard focus order.
  await salary.selectOption({ label: '20-50K' })
  expect(state.accounts[0].config.salary_min_yuan).toBe(50000)
  expect(await page.locator('dialog[open]').evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true)
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
  await salary.scrollIntoViewIfNeeded()
  await salary.focus()
  await page.screenshot({ path: info.outputPath('salary-select-mobile.png'), animations: 'disabled' })
})

test('评分权重在提交时校验，模型设置与黑名单可操作', async ({
  page,
}, testInfo) => {
  const state = await mockWorkspace(page)
  await page.goto('/')
  await nav(page, 'AI 与评分规则')
  await page.getByRole('button', { name: '修改 AI 配置', exact: true }).click()
  await page.locator('#global-ai-model').fill('updated-model')
  await page.getByRole('button', { name: '保存 AI 配置', exact: true }).click()
  await expect(page.getByText('全局 AI 配置已保存')).toBeVisible()
  expect(state.ai.model).toBe('updated-model')
  await page.getByRole('button', { name: '评分策略', exact: true }).click()
  await page.getByRole('button', { name: '修改评分规则', exact: true }).click()
  await page.locator('#global-rules-skills').fill('38')
  await expect(page.locator('#editor-error')).toHaveCount(0)
  await page.getByRole('button', { name: '保存评分规则', exact: true }).click()
  await expect(page.locator('#editor-error')).toContainText('合计必须为 100')
  await expect(page.locator('#editor-error')).toBeFocused()
  expect(state.rules.weights[0]).toBe(40)
  await page.locator('#global-rules-skills').fill('40')
  await page.locator('#global-rules-validity').fill('24')
  await page.getByRole('button', { name: '保存评分规则', exact: true }).click()
  await expect(page.getByText('全局评分规则已保存')).toBeVisible()
  expect(state.rules.validity_months).toBe(24)
  await page.screenshot({
    path: testInfo.outputPath('ui-rules.png'),
    fullPage: true,
  })
  await nav(page, '黑名单')
  await page.locator('#black-value').fill('测试排除公司')
  await page.locator('#black-reason').fill('不符合求职方向')
  await page.getByRole('button', { name: '添加规则', exact: true }).click()
  await expect(
    page.getByRole('rowheader', { name: '测试排除公司', exact: true }),
  ).toBeVisible()
  await page.getByRole('button', { name: '移除', exact: true }).click()
  await expect(page.getByText('还没有排除规则')).toBeVisible()
})

test('手机布局可读，账户切换不混用数据', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await mockWorkspace(page)
  await page.goto('/')
  await expect(
    page.getByRole('button', { name: '开启职位采集', exact: true }),
  ).toBeEnabled()
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true)
  await page.screenshot({
    path: testInfo.outputPath('ui-mobile.png'),
    fullPage: true,
  })
  await page.getByRole('button', { name: '打开导航', exact: true }).click()
  await nav(page, '职位与评分')
  await expect(
    page.getByRole('heading', { name: '职位与评分', exact: true }),
  ).toBeVisible()
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true)
  await page.locator('#current-account').selectOption('account-b')
  await expect(page.getByText('还没有符合条件的职位')).toBeVisible()
  await page.getByRole('button', { name: '打开导航', exact: true }).click()
  await nav(page, 'Boss 账户')
  await expect(page.locator('.config-overview')).toContainText('备用求职账户')
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  await expect(page.locator('#account-name')).toHaveValue('备用求职账户')
  await page.locator('#account-own-rules').check()
  await expect(page.locator('#account-rules-validity')).toBeVisible()
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true)
  await page.screenshot({
    path: testInfo.outputPath('ui-mobile-account.png'),
    fullPage: true,
  })
})

test('城市按中文、省份和拼音搜索，搜索不改配置，旧编号不丢失', async ({
  page,
}) => {
  const state = await mockWorkspace(page)
  state.accounts[1].config.city_code = '109999999'
  await page.goto('/')
  await nav(page, 'Boss 账户')
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  const city = page.getByLabel('期望工作城市', { exact: false })
  const search = page.getByLabel('搜索城市', { exact: true })
  await expect(page.locator('#boss-city option')).toHaveCount(375)
  await search.fill('广东')
  await expect(
    city.getByRole('option', { name: '深圳', exact: true }),
  ).toHaveCount(1)
  await expect(city).toHaveValue('101020100')
  await search.fill('不存在的地区')
  await expect(page.locator('#boss-city-search-help')).toContainText(
    '找到 0 项',
  )
  await expect(city).toHaveValue('101020100')
  await search.fill('suzhou')
  await expect(
    city.getByRole('option', { name: '苏州', exact: true }),
  ).toHaveCount(1)
  await expect(
    city.getByRole('option', { name: '宿州', exact: true }),
  ).toHaveCount(1)
  await search.fill('shenzhen')
  await search.press('Enter')
  expect(state.accounts[0].config.city_code).toBe('101020100')
  await city.selectOption({ label: '深圳' })
  expect(state.accounts[0].config.city_code).toBe('101020100')
  await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
  await expect(page.getByText('账户配置已保存', { exact: true })).toBeVisible()
  expect(state.accounts[0].config.city_code).toBe('101280600')
  await expect(
    page.getByRole('rowheader', { name: /我的 Boss 账户/ }).locator('..'),
  ).toContainText('深圳')
  await page.locator('#current-account').selectOption('account-b')
  await page.getByRole('button', { name: '修改当前账户', exact: true }).click()
  await expect(city).toHaveValue('109999999')
  await expect(city.locator('option:checked')).toHaveText(
    '已保存地区（字典待更新）',
  )
  await search.fill('北京')
  await expect(city).toHaveValue('109999999')
  await page.getByRole('button', { name: '保存账户配置', exact: true }).click()
  await expect(page.getByText('账户配置已保存', { exact: true })).toBeVisible()
  expect(state.accounts[1].config.city_code).toBe('109999999')
})
