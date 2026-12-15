// Backend page scripts exercised against offline DOM fixtures; no Boss requests are made.
import { test, expect } from '@playwright/test'
import { readFileSync } from 'node:fs'

const source = readFileSync(new URL('../../backend/src/service/browser.rs', import.meta.url), 'utf8')
function script(name: string) {
  const match = source.match(new RegExp(`const ${name}: &str = r#"([\\s\\S]*?)"#;`))
  if (!match) throw new Error(`missing backend script ${name}`)
  return match[1]
}
const cards = script('CARDS'), detail = script('DETAIL'), click = script('CLICK_CARD')

test('salary search dictionary reads only code and name from the current page store', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html', body: '<div id="app"></div>' }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  await page.evaluate(() => { (document.querySelector('#app') as any).__vue__ = { $store: { state: { jobRecommend: {
    allConditions: { salaryList: [{ code: 61, name: '20-50K', privateToken: 'not-for-output' }] },
    jobs: ['not-for-output'],
  } } } } })
  const value = await page.evaluate(code => new Function(code)(), script('SALARY_OPTIONS'))
  expect(value).toEqual({ source: 'page_salary_list', options: [{ code: '61', name: '20-50K' }] })
  expect(JSON.stringify(value)).not.toContain('not-for-output')
})

test('salary dictionary supports the verified filter component and never invents missing codes', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html', body: '<div class="c-filter-condition"></div>' }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  expect((await page.evaluate(code => new Function(code)(), script('SALARY_OPTIONS'))).source).toBe('missing')
  await page.evaluate(() => { (document.querySelector('.c-filter-condition') as any).__vue__ = {
    salaryList: [{ code: '82', name: '50K以上', token: 'private' }],
  } })
  expect((await page.evaluate(code => new Function(code)(), script('SALARY_OPTIONS'))).options).toEqual([{ code: '82', name: '50K以上' }])
  await page.goto('https://www.zhipin.com/')
  expect((await page.evaluate(code => new Function(code)(), script('SALARY_OPTIONS'))).source).toBe('wrong_page')
})

test('verified empty search requires a loaded result, response marker and matching filters', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html', body: '<div class="page-jobs-main"></div>' }))
  await page.goto('https://www.zhipin.com/web/geek/jobs?query=Rust&city=101020100&salary=65')
  const value = { $options: { name: 'PageJobs' }, loading: false, jobList: [], currentLid: 'private-response-marker', hasMore: false, formData: { query: 'Rust', city: '101020100', salary: '65' } }
  for (const [patch, expected] of [[{},true],[{ loading:true },false],[{ currentLid:'' },false],[{ jobList:[{}] },false],[{ formData:{ ...value.formData, salary:'64' } },false]] as const) {
    await page.evaluate(vm => { (document.querySelector('.page-jobs-main') as any).__vue__ = vm }, { ...value, ...patch })
    expect(await page.evaluate(code => new Function(code)(), script('EMPTY_SEARCH'))).toBe(expected)
  }
})

test('passport security page is verification while job securityId query stays logged in', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: '<li class="nav-figure">已登录账户</li>' }))
  await page.goto('https://www.zhipin.com/web/passport/zp/security.html')
  expect(await page.evaluate(code => new Function(code)(), script('LOGIN_STATUS'))).toBe('verification')
  await page.goto('https://www.zhipin.com/job_detail/test.html?securityId=verify-token')
  expect(await page.evaluate(code => new Function(code)(), script('LOGIN_STATUS'))).toBe('logged_in')
})

test('homepage recommendation links are never treated as search cards', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: '<a href="/job_detail/home-recommendation.html">首页推荐职位</a>' }))
  await page.goto('https://www.zhipin.com/')
  const value = await page.evaluate(code => new Function(code)(), cards)
  expect(value).toEqual([])
})

test('inline list details follow the clicked card and keep the list page', async ({ page }) => {
  const description = '负责Rust后端服务开发、数据库访问、业务接口设计、自动化测试和服务维护，参与团队协作。'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `
    <ul class="rec-job-list">
      <li class="job-card-box"><div class="job-card-body" data-id="first">职位一</div></li>
      <li class="job-card-box"><div class="job-card-body" data-id="second">职位二</div></li>
    </ul><div class="job-detail-box"></div>
    <script>document.querySelectorAll('.job-card-body').forEach(e=>e.onclick=()=>{
      document.querySelector('.job-detail-box').innerHTML='<h2 class="job-name">Rust工程师'+e.dataset.id+'</h2><div class="job-sec-text">${description}</div><div class="company-name">当前职位公司</div><a class="more-job-btn" href="/job_detail/'+e.dataset.id+'.html">查看详情</a>'
    })</script>` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs?query=Rust')
  expect(await page.evaluate(code => new Function(code)(), cards)).toEqual([
    { index: 0, inline: true, url: null }, { index: 1, inline: true, url: null },
  ])
  for (const index of [0, 1]) {
    expect(await page.evaluate(({ code, index }) => new Function(code)(index), { code: click, index })).toBe(true)
    const value = await page.evaluate(code => new Function(code)(), detail)
    expect(value.title).toBe(`Rust工程师${index ? 'second' : 'first'}`)
    expect(value.job_url).toBe(`https://www.zhipin.com/job_detail/${index ? 'second' : 'first'}.html`)
    expect(value.description).toBe(description)
    expect(value.page_url).toBe('https://www.zhipin.com/web/geek/jobs')
  }
})

test('public details support structured JobPosting text without old CSS selectors', async ({ page }) => {
  const posting = { '@type': 'JobPosting', title: 'Rust开发工程师', hiringOrganization: { name: '结构化示例公司' }, description: '<p>负责后端服务设计和开发。</p><p>维护数据库、业务接口、自动化测试并参与工程优化。</p>', jobLocation: { address: { addressRegion: '四川', addressLocality: '成都', streetAddress: '武侯区示例路' } } }
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<li class="job-card-box"><div class="job-address-desc">推荐岗位的北京地址</div></li><script type="application/ld+json">${JSON.stringify(posting)}</script>` }))
  await page.goto('https://www.zhipin.com/job_detail/structured.html')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.title).toBe(posting.title)
  expect(value.company).toBe(posting.hiringOrganization.name)
  expect(value.description).toContain('维护数据库')
  expect(value.description).not.toContain('<p>')
  expect(value.location).toBe('四川 成都 武侯区示例路')
  expect(value.location_source).toBe('json_ld')
})

test('modern job-detail-body desc keeps full JD and excludes company descriptions', async ({ page }) => {
  const duties = '负责Rust后端服务设计开发，参与MySQL数据库建模、接口开发、自动化测试和服务性能优化。'
  const requirements = '任职要求：具备三年以上后端开发经验，熟悉Rust异步运行时、SQL和团队协作流程。'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `
    <div class="desc">页面其他简介不能作为职位正文</div>
    <div class="job-detail-container"><div class="job-detail-box">
      <div class="job-detail-header"><h2 class="job-name">Rust工程师</h2></div>
      <div class="job-detail-body"><h3>职位描述</h3><p class="desc">${duties}</p><p class="desc">${requirements}</p><p class="job-address-desc">上海办公地址</p></div>
      <a class="more-job-btn" href="/job_detail/current.html">查看职位</a>
    </div><div class="company-name">当前公司</div><div class="desc">这是公司介绍，不能追加到JD</div></div>` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs?query=Rust')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.title).toBe('Rust工程师')
  expect(value.company).toBe('当前公司')
  expect(value.job_url).toBe('https://www.zhipin.com/job_detail/current.html')
  expect(value.description).toBe(`${duties}\n\n${requirements}`)
  expect(value.location).toBe('上海办公地址')
  expect(value.location_source).toBe('inline_dom')
  expect(value.location_selector).toBe('.job-address-desc')
  expect(value.description_source).toBe('inline_dom')
  expect(value.description_selector).toBe('.job-detail-body p.desc')
  expect(value.detail_panel_found).toBe(true)
})

test('hidden old panels never provide fields for the visible current job', async ({ page }) => {
  const current = '当前职位负责Rust后端开发、数据库设计、业务接口维护和测试，要求具有异步编程与团队协作经验。'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `
    <div class="job-detail-container" style="display:none"><div class="job-name">旧岗位</div><div class="job-sec-text">不允许读取旧岗位的完整介绍内容</div><a class="more-job-btn" href="/job_detail/old.html">旧详情</a></div>
    <div class="job-detail-container" aria-hidden="true"><div class="job-name">另一个隐藏岗位</div><div class="job-sec-text">不可读取隐藏岗位</div></div>
    <div class="job-detail-container"><div class="job-detail-box"><h2 class="job-name">当前岗位</h2><div class="job-detail-body"><p class="desc">${current}</p></div><a class="more-job-btn" href="/job_detail/current.html">详情</a></div></div>` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.title).toBe('当前岗位')
  expect(value.job_url).toBe('https://www.zhipin.com/job_detail/current.html')
  expect(value.description).toBe(current)
})

test('missing inline JD stays empty rather than borrowing global or structured job text', async ({ page }) => {
  const unrelated = '其他职位的职责描述足够长但不属于当前岗位，绝不能将它作为当前职位正文入库或提交AI评分。'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `
    <div class="job-sec-text">${unrelated}</div><div class="job-detail-container"><h2 class="job-name">当前岗位</h2><div class="job-detail-body"></div><div class="desc">公司介绍</div><a class="more-job-btn" href="/job_detail/current.html">详情</a></div>
    <script type="application/ld+json">${JSON.stringify({ '@type': 'JobPosting', title: '其他岗位', description: unrelated })}</script>` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.title).toBe('当前岗位')
  expect(value.description).toBe('')
  expect(value.description_source).toBe('missing')
})

test('public detail keeps the h1 title separate from salary and excludes company introduction from JD', async ({ page }) => {
  const jd = '岗位职责：负责Rust服务开发和接口维护。\n任职要求：至少3年开发经验，熟悉数据库和自动化测试。'
  await page.route('**/*', route => route.fulfill({ contentType:'text/html; charset=utf-8', body:`
    <div class="job-banner"><div class="name"><h1>Rust工程师</h1><span class="salary">20-30K</span></div></div>
    <div class="job-detail">
      <div class="job-detail-section"><h3>职位描述</h3><div class="job-sec-text">${jd.replaceAll('\n','<br>')}</div></div>
      <div class="job-detail-section job-detail-company"><h3>公司介绍</h3><div class="detail-section-item company-info-box"><div class="job-sec-text fold-text">公司从事食品、金融行业与全球业务，这些内容不能作为岗位要求。</div></div></div>
    </div>` }))
  await page.goto('https://www.zhipin.com/job_detail/current.html')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.title).toBe('Rust工程师')
  expect(value.salary).toBe('20-30K')
  expect(value.description).toBe(jd)
  expect(value.description).not.toContain('公司从事')
})

test('public detail includes only labeled job sections, not unlabeled company data or recommendations', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType:'text/html; charset=utf-8', body:`
    <div class="job-detail-section"><h3>岗位职责：</h3><div class="job-sec-text">负责Rust服务研发。</div></div>
    <div class="job-sec"><h3>任职要求</h3><div class="job-sec-text">熟悉SQL和异步编程。</div></div>
    <div class="job-detail-company"><div class="job-sec-text">公司简介不得混入。</div></div>
    <div class="job-detail-section"><h3>推荐职位</h3><div class="job-sec-text">另一个岗位要求5年经验。</div></div>` }))
  await page.goto('https://www.zhipin.com/job_detail/current.html')
  expect((await page.evaluate(code => new Function(code)(), detail)).description).toBe('负责Rust服务研发。\n\n熟悉SQL和异步编程。')
})

test('public legacy JD combines responsibilities and requirements without duplicating nested nodes', async ({ page }) => {
  const duties = '负责Rust服务研发与业务接口维护，参与数据库建模与自动化测试。'
  const requirements = '任职要求：熟悉Rust、SQL、异步编程与团队协作。'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<div class="job-banner"><h1>Rust工程师</h1></div><div class="job-sec-text">${duties}<span class="job-sec-text">${requirements}</span></div>` }))
  await page.goto('https://www.zhipin.com/job_detail/legacy.html')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.description).toBe(`${duties}${requirements}`)
  expect(value.description_source).toBe('public_dom')
})

function salaryPanel(markup: string, jobInfo?: Record<string, unknown>, brandComInfo?: Record<string, unknown>, bossInfo?: Record<string, unknown>) {
  const component = jobInfo || brandComInfo || bossInfo ? `<script>document.querySelector('.job-detail-box').__vue__=${JSON.stringify({ $props: { data: { securityId: 'not-for-output', jobInfo, brandComInfo, bossInfo } } })}</script>` : ''
  return `<div class="job-detail-container"><div class="job-detail-box"><div class="job-detail-header"><h2 class="job-name">当前岗位</h2>${markup}</div><div class="job-detail-body"><p class="desc">负责Rust后端服务开发、数据库访问和业务接口维护，具备异步编程及团队协作经验。</p></div><a class="more-job-btn" href="/job_detail/current.html">详情</a></div></div>${component}`
}

test('font-encoded salary reads plaintext only from the current matching job component', async ({ page }) => {
  const encoded = '\uE034\uE036-\uE036\uE036K'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel(`<span class="job-salary">${encoded}</span>`, { encryptId: 'current', salaryDesc: '35-55K', encryptUserId: 'not-for-output' }) }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.salary).toBe('35-55K')
  expect(value.salary_source).toBe('inline_component')
  expect(value.salary_selector).toBe('.job-detail-header .job-salary')
  expect(value.salary_dom_encoded).toBe(true)
  expect(value.salary_identity_match).toBe(true)
  expect(JSON.stringify(value)).not.toContain('not-for-output')
})

test('plain modern salary retains bonus text without using another list card salary', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<li class="job-card-box"><span class="job-salary">80-100K</span></li>${salaryPanel('<span class="job-salary">20-30K<span>·14薪</span></span>')}` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.salary).toBe('20-30K·14薪')
  expect(value.salary_source).toBe('inline_dom')
  expect(value.salary_dom_encoded).toBe(false)
})

test('mismatched job data cannot provide salary even when a DOM salary is present', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('<span class="job-salary">35-55K</span>', { encryptId: 'previous-job', salaryDesc: '80-100K' }) }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.salary).toBe('')
  expect(value.salary_source).toBe('job_mismatch')
  expect(value.salary_identity_match).toBe(false)
})

test('unknown encoded salary is never guessed from fixed glyph offsets', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('<span class="job-salary">\uE034\uE036-\uE036\uE036K</span>') }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.salary).toBe('')
  expect(value.salary_source).toBe('unreadable_font')
})

test('missing current salary does not fall back to other list cards', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<li class="job-card-box"><span class="job-salary">80-100K</span><span class="salary">80-100K</span></li>${salaryPanel('')}` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.salary).toBe('')
  expect(value.salary_source).toBe('missing')
})

test('public salary supports modern and legacy header selectors', async ({ page }) => {
  let salaryClass = 'job-salary'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<div class="job-banner"><h1>Rust岗位</h1><span class="${salaryClass}">15-25K·16薪</span></div><div class="job-sec-text">负责Rust后端服务开发、数据库设计、业务接口开发和测试，参与团队协作。</div>` }))
  for (const cls of ['job-salary', 'salary']) {
    salaryClass = cls
    await page.goto('https://www.zhipin.com/job_detail/current.html')
    const value = await page.evaluate(code => new Function(code)(), detail)
    expect(value.salary).toBe('15-25K·16薪')
    expect(value.salary_source).toBe('public_dom')
  }
})

test('location uses only matching job component address and avoids repeating the city', async ({ page }) => {
  let address = '成都武侯区示例中心'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('<span class="job-area">不应采用的旧地点</span>', { encryptId: 'current', locationName: '成都', address, location: 101270100, securityId: 'not-for-output' }) }))
  for (const [raw, expected] of [['成都武侯区示例中心', '成都武侯区示例中心'], ['武侯区示例中心', '成都 武侯区示例中心']]) {
    address = raw!
    await page.goto('https://www.zhipin.com/web/geek/jobs')
    const value = await page.evaluate(code => new Function(code)(), detail)
    expect(value.location).toBe(expected)
    expect(value.location_source).toBe('inline_component')
    expect(value.location_identity_match).toBe(true)
    expect(JSON.stringify(value)).not.toContain('not-for-output')
  }
})

test('location DOM fallback stays in the current panel when component identity is unavailable', async ({ page }) => {
  const markup = '<div class="job-address-desc">杭州西湖区\n示例办公楼</div>'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<li class="job-card-box"><div class="job-address-desc">其他职位的北京地址</div></li>${salaryPanel(markup, { address: '未经标识核对的地址', locationName: '成都' })}` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.location).toBe('杭州西湖区 示例办公楼')
  expect(value.location_source).toBe('inline_dom')
  expect(value.location_selector).toBe('.job-address-desc')
  expect(value.location_identity_match).toBeNull()
})

test('mismatched job component cannot provide a location or fall back to stale DOM', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('<div class="job-address-desc">上海办公地址</div>', { encryptId: 'previous', locationName: '北京', address: '旧职位地址' }) }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.location).toBe('')
  expect(value.location_source).toBe('job_mismatch')
  expect(value.location_identity_match).toBe(false)
})

test('missing inline location never borrows hidden panels, other jobs, or search city', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<div class="job-detail-container" style="display:none"><div class="job-address-desc">隐藏旧地址</div></div><div class="job-area">其他职位的北京地点</div>${salaryPanel('', { encryptId: 'current', location: 101270100 })}` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs?city=101010100')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.location).toBe('')
  expect(value.location_source).toBe('missing')
})

test('unreadable or oversized location prefers the verified city and otherwise remains unknown', async ({ page }) => {
  let info: Record<string, unknown> = {}
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('', { encryptId: 'current', ...info }) }))
  for (const address of ['\uE034\uE036', '长'.repeat(201)]) {
    info = { address, locationName: '成都' }
    await page.goto('https://www.zhipin.com/web/geek/jobs')
    const value = await page.evaluate(code => new Function(code)(), detail)
    expect(value.location).toBe('成都')
    expect(value.location_source).toBe('inline_component')
  }
  info = { address: '\uE034\uE036' }
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  expect((await page.evaluate(code => new Function(code)(), detail)).location).toBe('')
})

test('public location reads an explicit address and never uses experience and education text', async ({ page }) => {
  let address = '<div class="job-location"><div class="location-address">上海浦东新区示例路</div></div>'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<div class="job-primary"><div class="info-primary"><p>3-5年 本科</p></div></div>${address}` }))
  await page.goto('https://www.zhipin.com/job_detail/current.html')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.location).toBe('上海浦东新区示例路')
  expect(value.location_source).toBe('public_dom')
  expect(value.location_selector).toBe('.job-location .location-address')
  address = ''
  await page.goto('https://www.zhipin.com/job_detail/current.html')
  expect((await page.evaluate(code => new Function(code)(), detail)).location).toBe('')
})

test('company comes from the current matching job payload without recruiter title or private fields', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<li class="job-card-box"><span class="company-name">其他职位公司</span></li>${salaryPanel('<div class="company-name">不应优先的DOM公司</div><div class="boss-info-attr">当前软件公司 · 人事</div>', { encryptId: 'current' }, { brandName: '当前软件公司', encryptBrandId: 'not-for-output' }, { brandName: '当前软件公司', title: '人事', name: '王女士', securityId: 'not-for-output' })}` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.company).toBe('当前软件公司')
  expect(value.company_source).toBe('inline_component')
  expect(value.company_identity_match).toBe(true)
  expect(value.recruiter).toBe('王女士')
  expect(value.recruiter_source).toBe('inline_component')
  expect(value.recruiter_id).toBe('')
  expect(JSON.stringify(value)).not.toContain('not-for-output')
})

test('matching recruiter brand is a company fallback when brandComInfo is missing', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('', { encryptId: 'current' }, undefined, { brandName: '招聘者所在公司', title: '技术负责人' }) }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.company).toBe('招聘者所在公司')
  expect(value.company_source).toBe('inline_component')
})

test('recruiter name is bound to the current job and never exports private identifiers', async ({ page }) => {
  let job = 'current'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('<span class="boss-name">旧DOM姓名</span>', { encryptId: job }, undefined, { name: '李女士', encryptUserId: 'private-recruiter-id', securityId: 'private-token' }) }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  let value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.recruiter).toBe('李女士')
  expect(value.recruiter_source).toBe('inline_component')
  expect(value.recruiter_identity_match).toBe(true)
  expect(value.recruiter_id).toBe('')
  expect(JSON.stringify(value)).not.toContain('private-')
  job = 'previous'
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.recruiter).toBe('')
  expect(value.recruiter_source).toBe('job_mismatch')
})

test('unverified recruiter data uses scoped visible DOM and ignores hidden panels and recommendation cards', async ({ page }) => {
  let name = '周女士'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<div class="job-detail-container" hidden><span class="boss-name">隐藏姓名</span></div><li class="job-card-box"><span class="boss-name">推荐姓名</span></li>${salaryPanel(`<div class="job-boss-info"><span class="name">${name}</span></div>`, undefined, undefined, { name: '归属未确认的姓名' })}` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  let value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.recruiter).toBe('周女士')
  expect(value.recruiter_source).toBe('inline_dom')
  expect(value.recruiter_selector).toBe('.job-boss-info .name')
  name = ''
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.recruiter).toBe('')
  expect(value.recruiter_source).toBe('missing')
})

for (const container of ['boss-info', 'job-boss-info']) {
  test(`public recruiter name excludes both online and active-time nodes in ${container}`, async ({ page }) => {
    await page.route('**/*', route => route.fulfill({ contentType:'text/html; charset=utf-8', body:`<div class="${container}"><h2 class="name">谷女士<i class="icon-vip">VIP</i><span class="boss-online-tag">在线</span><span hidden>旧姓名</span></h2></div>` }))
    await page.goto('https://www.zhipin.com/job_detail/current.html')
    const status = page.locator(`.${container} .name > span`).first()
    for (const [className,text] of [['boss-online-tag','在线'],['boss-active-time','刚刚活跃'],['boss-active-time','近期活跃'],['boss-online-tag','在线']]) {
      await status.evaluate((node, next) => { node.className=next.className;node.textContent=next.text }, { className,text })
      expect((await page.evaluate(code => new Function(code)(), detail)).recruiter).toBe('谷女士')
    }
    // Text inside the actual name is preserved; only verified status nodes are omitted.
    await page.locator(`.${container} .name`).evaluate(node => { node.firstChild!.textContent='在线女士' })
    expect((await page.evaluate(code => new Function(code)(), detail)).recruiter).toBe('在线女士')
    await page.locator(`.${container} .name`).evaluate(node => {
      const badge=document.createElement('span');badge.className='boss-active-time';badge.textContent='刚刚活跃'
      node.replaceChildren(badge)
    })
    expect((await page.evaluate(code => new Function(code)(), detail)).recruiter).toBe('')
  })
}

test('public recruiter name excludes recommendation cards and keeps missing data empty', async ({ page }) => {
  let name = '陈先生'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<li class="job-card-box"><span class="boss-name">推荐姓名</span></li><div class="boss-info"><span class="name">${name}</span></div>` }))
  await page.goto('https://www.zhipin.com/job_detail/current.html')
  expect((await page.evaluate(code => new Function(code)(), detail)).recruiter).toBe('陈先生')
  name = '\uE000'
  await page.goto('https://www.zhipin.com/job_detail/current.html')
  expect((await page.evaluate(code => new Function(code)(), detail)).recruiter).toBe('')
})

test('recruiter company row extracts company before the title and preserves middle dots in its name', async ({ page }) => {
  let row = ''
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel(`<span class="boss-name">王女士</span><div class="boss-info-attr">${row}</div>`) }))
  for (const title of ['人事', 'HRBP', '技术负责人']) {
    row = `示例 · 创新科技 \n · ${title}`
    await page.goto('https://www.zhipin.com/web/geek/jobs')
    const value = await page.evaluate(code => new Function(code)(), detail)
    expect(value.company).toBe('示例 · 创新科技')
    expect(value.recruiter).toBe('王女士')
    expect(value.company_source).toBe('inline_dom')
    expect(value.company_selector).toBe('.boss-info-attr')
    expect(value.company_identity_match).toBeNull()
  }
})

test('unverified component names cannot override a visible recruiter company row', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('<div class="boss-info-attr">DOM已显示公司 · 人事</div>', undefined, { brandName: '无法确认归属的公司' }) }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.company).toBe('DOM已显示公司')
  expect(value.company_source).toBe('inline_dom')
})

test('mismatched job payload cannot supply company or fall back to possibly stale company DOM', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('<div class="company-name">旧公司DOM</div><div class="boss-info-attr">旧公司 · 人事</div>', { encryptId: 'previous' }, { brandName: '旧公司' }) }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.company).toBe('')
  expect(value.company_source).toBe('job_mismatch')
  expect(value.company_identity_match).toBe(false)
})

test('missing company never borrows hidden panels, list cards, or global JobPosting data inline', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<div class="job-detail-container" hidden><div class="company-name">隐藏旧公司</div></div><li class="job-card-box"><span class="company-name">推荐公司</span><div class="boss-info-attr">推荐公司 · 人事</div></li><script type="application/ld+json">{"@type":"JobPosting","hiringOrganization":{"name":"全局公司"}}</script>${salaryPanel('<div class="boss-info-attr">人事</div>')}` }))
  await page.goto('https://www.zhipin.com/web/geek/jobs')
  const value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.company).toBe('')
  expect(value.company_source).toBe('missing')
})

test('public company keeps legacy nodes and recruiter rows while excluding recommendation cards', async ({ page }) => {
  let markup = '<div class="sider-company"><div class="company-name">公开详情公司</div></div>'
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<li class="job-card-box"><div class="sider-company"><div class="company-name">推荐公司</div></div><div class="boss-info-attr">推荐公司 · 人事</div></li>${markup}` }))
  await page.goto('https://www.zhipin.com/job_detail/current.html')
  let value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.company).toBe('公开详情公司')
  expect(value.company_source).toBe('public_dom')
  markup = '<div class="boss-info-attr">公开招聘公司 · 人事</div>'
  await page.goto('https://www.zhipin.com/job_detail/current.html')
  value = await page.evaluate(code => new Function(code)(), detail)
  expect(value.company).toBe('公开招聘公司')
  expect(value.company_selector).toBe('.boss-info-attr')
})

test('unreadable or oversized company data stays unknown rather than saving a guessed name', async ({ page }) => {
  let name = ''
  await page.route('**/*', route => route.fulfill({ contentType: 'text/html; charset=utf-8', body: salaryPanel('', { encryptId: 'current' }, { brandName: name }) }))
  for (const value of ['\uE034\uE036', '长'.repeat(301), '']) {
    name = value
    await page.goto('https://www.zhipin.com/web/geek/jobs')
    expect((await page.evaluate(code => new Function(code)(), detail)).company).toBe('')
  }
})
