import { test, expect, type Page } from '@playwright/test'
import { mockWorkspace } from './fixtures'

async function openResumeEditor(page: Page) {
  const state = await mockWorkspace(page)
  await page.goto('/')
  await page
    .getByRole('navigation', { name: '主导航' })
    .getByRole('button', { name: '我的简历', exact: true })
    .click()
  await page.getByRole('button', { name: '新增简历', exact: true }).click()
  return state
}
test('绘制顺序错乱的PDF按版面恢复项目、教育标题、学历专业和日期', async ({
  page,
  browser,
}) => {
  const maker = await browser.newPage()
  let pdf: Buffer
  try {
    // DOM/painting order intentionally differs from visible top-to-bottom reading order.
    await maker.setContent(`<html lang="zh-CN"><head><style>body{margin:0;font:14px sans-serif}main{position:relative;height:760px}p,h2{position:absolute;left:24px;margin:0;line-height:20px}p{right:24px}span{float:right}h2{font-size:18px}</style></head><body><main>
      <p style="top:70px"><b>示例软件项目</b><span>2021-2025</span></p>
      <p style="top:560px"><b>示例大学</b> 本科 软件工程<span>2005-2009</span></p>
      <p style="top:100px">项目职责：负责 Rust 后端、MySQL 数据库、接口开发和自动化测试。</p>
      <p style="top:130px">项目成果：维护业务服务并优化性能，参与代码评审和团队协作。</p>
      <h2 style="top:520px">教育经历</h2>
      <h2 style="top:620px">资格证书</h2>
      <p style="top:660px">示例资格证书</p>
    </main></body></html>`)
    await maker.evaluate(() => document.fonts.ready)
    pdf = await maker.pdf({ format: 'A4', printBackground: true })
  } finally {
    await maker.close()
  }
  // Older macOS WKWebView lacks these APIs. PDF.js's legacy build must supply them.
  await page.addInitScript(() => {
    Reflect.deleteProperty(Promise, 'withResolvers')
    Reflect.deleteProperty(Promise, 'try')
  })
  await page.route('**/assets/pdfWorker-*.js', async route => {
    const response = await route.fetch()
    await route.fulfill({ response, body: `Reflect.deleteProperty(Promise, 'withResolvers'); Reflect.deleteProperty(Promise, 'try');\n${await response.text()}` })
  })
  const state = await openResumeEditor(page),
    before = state.resumes.length
  await page
    .locator('#resume-file')
    .setInputFiles({
      name: '绘制顺序回归.pdf',
      mimeType: 'application/pdf',
      buffer: pdf,
    })
  await expect(page.locator('#resume-content')).toHaveValue(/示例大学/)
  const content = await page.locator('#resume-content').inputValue()
  const lines = content.split('\n').filter(Boolean)
  expect(lines.find((line) => line.includes('示例大学'))).toBe(
    '示例大学 本科 软件工程 2005-2009',
  )
  expect(content.indexOf('项目成果')).toBeLessThan(content.indexOf('教育经历'))
  expect(content.indexOf('教育经历')).toBeLessThan(content.indexOf('示例大学'))
  expect(content.indexOf('示例大学')).toBeLessThan(content.indexOf('资格证书'))
  expect(content).toContain('示例软件项目 2021-2025')
  expect(state.resumes.length).toBe(before)
  await page
    .getByRole('button', { name: '保存并启用简历', exact: true })
    .click()
  expect(state.resumes[0].content).toBe(content)
  expect(state.resumes[0].account_id).toBe('account-a')
})

test('本地指定PDF的教育经历出现在项目之后、证书之前，且导入不自动保存', async ({
  page,
}) => {
  const path = process.env.RESUME_LAYOUT_TEST_PDF
  test.skip(!path, '可选本地PDF回归；不把个人简历加入仓库')
  const state = await openResumeEditor(page),
    before = state.resumes.length
  await page.locator('#resume-file').setInputFiles(path!)
  await expect(page.locator('#resume-content')).toHaveValue(/教育经历/)
  const content = await page.locator('#resume-content').inputValue()
  const school = content
    .split('\n')
    .find((line) => /大学.*本科.*\d{4}\s*[-～]\s*\d{4}/u.test(line))
  expect(!!school, '学校、学历、专业和时间应保留在同一行').toBe(true)
  expect(content.indexOf('教育经历')).toBeLessThan(content.indexOf(school!))
  expect(content.indexOf(school!)).toBeLessThan(content.indexOf('资格证书'))
  expect(
    content.slice(content.indexOf('教育经历'), content.indexOf('资格证书')),
  ).not.toMatch(/接口对接|项目维护|外包项目/u)
  expect(state.resumes.length).toBe(before)
})
