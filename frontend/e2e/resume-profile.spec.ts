import { test, expect } from '@playwright/test'
import { mockWorkspace } from './fixtures'

const ready = (id: string, state = 'ready') => ({
  resume_id: id, state,
  reason: state === 'historical' ? '当前AI配置已变化，下方是此简历此前生成的资料。' : null,
  profile: {
    id: `profile-${id}`, created_at: '2026-12-08T06:00:00', source_chars: 4500, profile_chars: 1800,
    input_tokens: null, output_tokens: 320,
    facts: [
      { kind: 'skill', keywords: ['Rust', 'MySQL'], evidence: '熟悉Rust和MySQL，承担服务接口开发。' },
      { kind: 'project', keywords: ['构建分发'], evidence: '完成移动端构建分发与前后端DevOps。' },
      { kind: 'education', keywords: ['信息与计算科学'], evidence: '示例大学 本科 信息与计算科学 2005-2009' },
    ],
  },
})
const empty = (id: string) => ({ resume_id: id, state: 'empty', profile: null,
  reason: '当前简历尚未生成AI精简资料。开启AI评分且有职位需要新评分时，会先整理并保存资料。' })
async function openResume(page: import('@playwright/test').Page) {
  await page.goto('/')
  await page.getByRole('navigation', { name: '主导航' }).getByRole('button', { name: '我的简历', exact: true }).click()
}

test('我的简历展示实际分类事实与关键词，教育不混入项目，刷新不请求AI', async ({ page }, info) => {
  await mockWorkspace(page)
  const writes: string[] = []
  page.on('request', r => { if (r.method() !== 'GET') writes.push(r.url()) })
  await page.route('**/api/resumes/*/profile?*', route => route.fulfill({ json: ready('resume-a') }))
  await openResume(page)
  const panel = page.locator('.resume-ai-profile')
  await expect(panel.getByRole('heading', { name: 'AI精简资料', exact: true })).toBeVisible()
  await expect(panel).toContainText('可用于评分')
  await expect(panel.locator('[data-kind=skill]')).toContainText('Rust')
  await expect(panel.locator('[data-kind=education]')).toContainText('信息与计算科学')
  await expect(panel.locator('[data-kind=project]')).not.toContainText('示例大学')
  await expect(panel).toContainText('输入 未记录 · 输出 320')
  await panel.getByRole('button', { name: '刷新AI资料', exact: true }).click()
  await expect(panel).toContainText('熟悉Rust和MySQL')
  await panel.screenshot({ path: info.outputPath('resume-profile-desktop.png') })
  await page.setViewportSize({ width: 390, height: 844 })
  await panel.getByRole('button', { name: '刷新AI资料', exact: true }).focus()
  await expect(panel.getByRole('button', { name: '刷新AI资料', exact: true })).toBeFocused()
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
  await panel.screenshot({ path: info.outputPath('resume-profile-mobile.png') })
  expect(writes).toEqual([])
})

test('尚未生成和请求失败显示具体状态，评分完成后自动读取资料', async ({ page }) => {
  const state = await mockWorkspace(page)
  state.tasks.unshift({ id: 'preparing-profile', account_id: 'account-a', kind: 'score', state: 'running',
    created_at: '2026-12-08T06:00:00', details: { progress: { phase: 'preparing_resume' } } })
  let generated = false, failed = false
  await page.route('**/api/resumes/*/profile?*', route => route.fulfill(
    failed ? { status: 503, json: { error: '数据库暂不可用，请稍后刷新资料。' } } : { json: generated ? ready('resume-a') : empty('resume-a') },
  ))
  await openResume(page)
  const panel = page.locator('.resume-ai-profile')
  await expect(panel).toContainText('尚未生成')
  generated = true
  state.tasks[0].state = 'completed'
  await expect(panel).toContainText('可用于评分', { timeout: 12000 })
  failed = true
  await panel.getByRole('button', { name: '刷新AI资料', exact: true }).click()
  await expect(panel.getByRole('alert')).toContainText('数据库暂不可用')
  await expect(panel).not.toContainText('熟悉Rust和MySQL')
  failed = false
  await panel.getByRole('button', { name: '刷新AI资料', exact: true }).click()
  await expect(panel).toContainText('熟悉Rust和MySQL')
})

test('切换账户丢弃迟到结果，历史模型资料不标为当前可用', async ({ page }) => {
  const state = await mockWorkspace(page)
  state.resumes.push({ ...state.resumes[0], id: 'resume-b', account_id: 'account-b', title: '第二账户简历' })
  let entered = false
  await page.route('**/api/resumes/*/profile?*', async route => {
    const account = new URL(route.request().url()).searchParams.get('account_id')
    if (account === 'account-a') {
      entered = true
      await new Promise(resolve => setTimeout(resolve, 1000))
      await route.fulfill({ json: ready('resume-a') }).catch(() => undefined)
    } else await route.fulfill({ json: ready('resume-b', 'historical') })
  })
  await openResume(page)
  await expect.poll(() => entered).toBe(true)
  await page.locator('#current-account').selectOption('account-b')
  const panel = page.locator('.resume-ai-profile')
  await expect(panel).toContainText('此前生成的资料')
  await expect(panel).toContainText('第二账户简历')
  await page.waitForTimeout(1200)
  await expect(panel).not.toContainText('可用于评分')
  await expect(panel).not.toContainText('后端开发工程师 · 求职简历')
})
