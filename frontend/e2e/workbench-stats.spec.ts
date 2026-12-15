import {test,expect} from '@playwright/test'
import {mockWorkspace} from './fixtures'

test('account totals are separate from today and from the loaded job list',async({page},testInfo)=>{
  await mockWorkspace(page)
  await page.route('**/api/stats?**',route=>route.fulfill({json:new URL(route.request().url()).searchParams.get('account_id')==='account-a'
    ? {events:{viewed:48,scored:36},new_jobs:12,delivery:{sent:1},delivery_enabled:true,totals:{jobs:1003,delivery_sent:17}}
    : {events:{},new_jobs:0,delivery:{sent:0},delivery_enabled:true,totals:{jobs:0,delivery_sent:0}},
  }))
  await page.goto('/')
  await expect(page.getByRole('article',{name:'累计入库职位'})).toContainText('1003')
  await expect(page.getByRole('article',{name:'累计投递成功'})).toContainText('17')
  await expect(page.getByRole('region',{name:'今日概况'})).toContainText('48')
  await page.screenshot({path:testInfo.outputPath('workbench-totals-desktop.png'),fullPage:true})
  await page.setViewportSize({width:390,height:844})
  await page.screenshot({path:testInfo.outputPath('workbench-totals-mobile.png'),fullPage:true})
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true)
  await page.setViewportSize({width:1440,height:1000})
  await page.locator('#current-account').selectOption('account-b')
  await expect(page.getByRole('article',{name:'累计入库职位'}).locator('strong')).toHaveText('0')
  await expect(page.getByRole('article',{name:'累计投递成功'}).locator('strong')).toHaveText('0')
})

test('missing delivery ledger shows unavailable rather than a false successful count',async({page})=>{
  await mockWorkspace(page)
  await page.goto('/')
  const card=page.getByRole('article',{name:'累计投递成功'})
  await expect(card.locator('strong')).toHaveText('—')
  await expect(card).toContainText('投递账本尚未准备')
})
