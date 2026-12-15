import { test, expect } from '@playwright/test'
import { mockWorkspace } from './fixtures'
import { mockScoreAudit } from './score-audit-fixtures'

test('技术补充随简历版本保存，正文不变且不自动触发评分', async ({ page }, info) => {
  const state=await mockWorkspace(page), original=structuredClone(state.resumes[0]), tasks:string[]=[]
  page.on('request',r=>{if(r.method()==='POST'&&new URL(r.url()).pathname==='/api/tasks')tasks.push(r.url())})
  await page.goto('/')
  await page.getByRole('navigation',{name:'主导航'}).getByRole('button',{name:'我的简历',exact:true}).click()
  await page.getByRole('button',{name:'修改简历',exact:true}).click()
  const drawer=page.locator('dialog[open]')
  await page.getByLabel('熟悉技术',{exact:true}).fill('Java, Python, iOS, Android, HTML, Jenkins, K8s, Docker, Shell')
  await page.getByLabel('技术实践补充',{exact:true}).fill('使用Jenkins/Shell完成移动端自动化构建、Android发布及iOS重签分发。')
  await expect(page.getByLabel('简历正文',{exact:false})).toHaveValue(original.content)
  await page.getByRole('button',{name:'保存并启用简历',exact:true}).click()
  await expect(drawer).toBeHidden()
  const current=page.locator('.resume-preview')
  await expect(current.locator('.resume-supplement')).toContainText('本人补充的技术与实践')
  await expect(current.locator('.resume-skill-tags')).toContainText('Python')
  await expect(current).toContainText('移动端自动化构建')
  expect(state.resumes[0].content).toBe(original.content)
  expect(state.resumes[1]).toEqual(original)
  expect(tasks).toEqual([])
  await current.screenshot({path:info.outputPath('resume-skills-desktop.png')})
  await page.getByRole('button',{name:'修改简历',exact:true}).click()
  await expect(page.getByLabel('熟悉技术',{exact:true})).toHaveValue(state.resumes[0].technical_skills)
  await expect(page.getByLabel('技术实践补充',{exact:true})).toHaveValue(state.resumes[0].skill_practices)
})

test('手机端技术字段可访问，旧库未升级错误保留草稿',async({page},info)=>{
  await mockWorkspace(page)
  await page.setViewportSize({width:390,height:844})
  await page.goto('/')
  await page.getByRole('button',{name:'打开导航',exact:true}).click()
  await page.getByRole('navigation',{name:'主导航'}).getByRole('button',{name:'我的简历',exact:true}).last().click()
  await page.getByRole('button',{name:'修改简历',exact:true}).click()
  const skills=page.getByLabel('熟悉技术',{exact:true})
  await skills.fill('Java, Python')
  await skills.focus()
  await expect(skills).toBeFocused()
  await expect(skills).toHaveAttribute('aria-describedby','resume-technical-help')
  await page.getByLabel('技术实践补充',{exact:true}).fill('自动化构建分发。')
  await page.route('**/api/resumes', async route=>route.request().method()==='POST'?route.fulfill({status:400,json:{error:'简历技术补充字段尚未就绪，请先手动执行 backend/sql/upgrade_resume_skills.sql'}}):route.fallback())
  await page.getByRole('button',{name:'保存并启用简历',exact:true}).click()
  const drawer=page.locator('dialog[open]')
  await expect(drawer).toContainText('upgrade_resume_skills.sql')
  await expect(skills).toHaveValue('Java, Python')
  expect(await drawer.locator('.editor-body').evaluate(el=>el.scrollWidth<=el.clientWidth)).toBe(true)
  await drawer.locator('.editor-body').evaluate(el=>el.scrollTo(0,0))
  await page.screenshot({path:info.outputPath('resume-skills-mobile.png')})
})

test('技能审计标明本人确认来源和反向对照，不当作PDF原文',async({page})=>{
  const state=await mockScoreAudit(page), row=state.records['account-a']![0]
  row.resume.technical_skills='Python'
  row.resume.skill_practices='移动端自动化构建分发。'
  row.audit.result_json.core_coverage={protocol:'core-skills-v1',matched:1,partial:0,missing:1,earned:1,total:2,percentage:50,minimum:70,passed:false}
  row.audit.result_json.core_skill_sources=['declared_technology','resume']
  row.audit.result_json.assessment.core_skills=[
    {name:'Python',status:'matched',reason:'本人明确确认Python。',jd_evidence:'熟悉Python。',resume_evidence:'本人确认熟悉技术：Python。'},
    {name:'木工刀具研发',status:'missing',reason:'软件开发不能证明刀具研发。',jd_evidence:'木工刀具研发。',resume_evidence:'熟悉Rust接口开发。'},
  ]
  await page.goto('/')
  await page.getByRole('navigation',{name:'主导航'}).getByRole('button',{name:'评分审计',exact:true}).click()
  await page.locator('.audit-table tbody tr').first().getByRole('button',{name:'审计评分',exact:true}).click()
  const drawer=page.locator('.score-audit-drawer.ant-drawer-open')
  await expect(drawer.locator('.core-coverage')).toContainText('本人确认技术')
  await expect(drawer.locator('.core-coverage')).toContainText('反向对照，计 0')
  await drawer.getByRole('tab',{name:'当时输入',exact:true}).click()
  await expect(drawer.locator('.resume-supplement')).toContainText('Python')
})
