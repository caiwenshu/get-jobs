import { test, expect, type Page, type Browser } from '@playwright/test'
import { mockWorkspace } from './fixtures'

async function nav(page: Page, name: string) {
  await page.getByRole('navigation', { name: '主导航' }).getByRole('button', { name, exact: true }).click()
}
const status = (page: Page) => page.locator('.login-card [role=status]')

test('扫码状态自动更新、重复唤起保持登录、关闭和账户隔离', async ({ page }) => {
  const state = await mockWorkspace(page)
  await page.goto('/')
  await nav(page, 'Boss 账户')
  await expect(status(page)).toHaveText('浏览器未打开')
  await page.getByRole('button', { name: '打开浏览器登录', exact: true }).click()
  await expect(status(page)).toHaveText('等待扫码')
  state.loginStates['account-a'] = 'logged_in'
  await expect(status(page)).toHaveText('已登录', { timeout: 7000 })
  await page.getByRole('button', { name: '打开浏览器登录', exact: true }).click()
  await expect(status(page)).toHaveText('已登录')
  expect(state.loginRequests).toEqual(['account-a', 'account-a'])
  await page.screenshot({ path: '/private/tmp/get-jobs-login-desktop-20261204.png', fullPage: false })
  await page.getByRole('button', { name: '关闭账户窗口', exact: true }).click()
  await expect(status(page)).toHaveText('浏览器未打开')
  await expect(page.getByText('账户窗口已关闭，登录数据保留；采集前请重新打开', { exact: true })).toBeVisible()
  await page.locator('#current-account').selectOption('account-b')
  await expect(status(page)).toHaveText('浏览器未打开')
  await page.getByRole('button', { name: '打开浏览器登录', exact: true }).click()
  state.loginStates['account-b'] = 'logged_in'
  await expect(status(page)).toHaveText('已登录', { timeout: 7000 })
  await page.locator('#current-account').selectOption('account-a')
  await expect(status(page)).toHaveText('浏览器未打开')
})

test('切换账户后忽略旧账户延迟返回的登录状态', async ({ page }) => {
  await mockWorkspace(page)
  await page.goto('/')
  await nav(page, 'Boss 账户')
  await expect(status(page)).toHaveText('浏览器未打开')
  let requested = false
  await page.route('**/api/accounts/account-a/login-status', async route => {
    requested = true
    await new Promise(resolve => setTimeout(resolve, 1200))
    await route.fulfill({ contentType: 'application/json', body: JSON.stringify({ status: 'logged_in' }) }).catch(() => undefined)
  })
  // Start an automatic poll without disabling the account selector with a manual action.
  await page.getByRole('button', { name: '打开浏览器登录', exact: true }).click({ noWaitAfter: true })
  await expect.poll(() => requested).toBe(true)
  await page.locator('#current-account').selectOption('account-b')
  await expect(status(page)).toHaveText('浏览器未打开')
  await page.waitForTimeout(1500)
  await expect(status(page)).toHaveText('浏览器未打开')
})

async function makePdf(browser: Browser, kind: 'text' | 'scan' | 'long') {
  const maker = await browser.newPage()
  try {
    if (kind === 'scan') {
      await maker.setContent('<canvas width="600" height="400"></canvas>')
      const data = await maker.evaluate(() => {
        const canvas = document.querySelector('canvas')!, context = canvas.getContext('2d')!
        context.fillStyle = 'white'; context.fillRect(0, 0, 600, 400)
        context.fillStyle = 'black'; context.font = '24px sans-serif'; context.fillText('这是一张扫描图片，不含 PDF 文字层', 20, 50)
        return canvas.toDataURL('image/png')
      })
      await maker.setContent(`<img src="${data}" width="600" />`)
    } else {
      const count = kind === 'long' ? 31 : 2
      await maker.setContent(`<html lang="zh-CN"><head><style>body{font:18px sans-serif;line-height:1.7}section{break-after:page}section:last-child{break-after:auto}</style></head><body>${Array.from({ length: count }, (_, i) => `<section><h1>测试简历 第${i + 1}页</h1><p>五年后端开发经验，熟悉 Rust、MySQL、Redis 和分布式系统。负责接口设计、数据库访问、性能优化和自动化测试。</p><p>${i ? '项目经历：使用 Rust 构建消息服务，持续改进系统稳定性。' : '工作经历：2020年到2025年负责订单平台与服务维护。'}</p></section>`).join('')}</body></html>`)
    }
    await maker.evaluate(() => document.fonts.ready)
    return await maker.pdf({ format: 'A4', printBackground: true })
  } finally { await maker.close() }
}

test('中文多页PDF本机提取、核对后保存和手机布局', async ({ page, browser }) => {
  const state = await mockWorkspace(page), errors: string[] = [], warnings: string[] = []
  page.on('pageerror', error => errors.push(error.message))
  page.on('console', message => { if (['error', 'warning'].includes(message.type())) warnings.push(message.text()) })
  const pdf = await makePdf(browser, 'text')
  await page.goto('/')
  await expect(page).toHaveTitle('Get Jobs · 职位与简历匹配')
  await expect(page).toHaveURL(/\/$/)
  await expect(page.locator('vite-error-overlay')).toHaveCount(0)
  await nav(page, '我的简历')
  await page.getByRole('button', { name: '新增简历', exact: true }).click()
  const versions = state.resumes.length
  await page.locator('#resume-file').setInputFiles({ name: '中文多页简历.pdf', mimeType: 'application/pdf', buffer: pdf })
  await expect(page.locator('#resume-content')).toHaveValue(/Rust/)
  await expect(page.locator('#resume-content')).toHaveValue(/第2页/)
  await expect(page.locator('#resume-content')).toHaveValue(/项目经历/)
  await expect(page.getByText('已读取 2 页 PDF，请核对后保存', { exact: true })).toBeVisible()
  expect(state.resumes.length).toBe(versions)
  await page.screenshot({ path: '/private/tmp/get-jobs-pdf-desktop-20261204.png', fullPage: false })
  await page.getByRole('button', { name: '保存并启用简历', exact: true }).click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  expect(state.resumes[0].title).toBe('中文多页简历.pdf')
  expect(state.resumes[0].content).toContain('工作经历')
  expect(state.resumes[0].account_id).toBe('account-a')
  await page.setViewportSize({ width: 390, height: 844 })
  await page.evaluate(() => scrollTo(0, 0))
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
  await page.screenshot({ path: '/private/tmp/get-jobs-pdf-mobile-20261204.png', fullPage: false })
  expect(errors).toEqual([])
  expect(warnings).toEqual([])
})

test('扫描PDF、超大文件、页数超限和错误格式保留原草稿', async ({ page, browser }) => {
  await mockWorkspace(page)
  await page.goto('/')
  await nav(page, '我的简历')
  await page.getByRole('button', { name: '修改简历', exact: true }).click()
  const original = await page.locator('#resume-content').inputValue()
  for (const [name, buffer, message] of [
    ['扫描简历.pdf', await makePdf(browser, 'scan'), '没有可提取的文字'],
    ['页数超限.pdf', await makePdf(browser, 'long'), '最多支持 30 页'],
    ['超大文件.pdf', Buffer.alloc(10 * 1024 * 1024 + 1), '最大支持 10MB'],
    ['错误格式.docx', Buffer.from('not a PDF'), '请选择 PDF'],
    ['损坏简历.pdf', Buffer.from('%PDF-1.7\nbroken file'), 'PDF 文件损坏'],
    ['错误编码.txt', Buffer.from([255, 254, 192]), 'UTF-8 编码'],
  ] as const) {
    await page.locator('#resume-file').setInputFiles({ name, mimeType: name.endsWith('.pdf') ? 'application/pdf' : 'application/octet-stream', buffer })
    await expect(page.locator('#editor-error')).toContainText(message)
    await expect(page.locator('#resume-content')).toHaveValue(original)
  }
})
