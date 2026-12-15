// Executes the production sender against offline DOM fixtures; all requests intercepted.
import { test, expect, type Page } from '@playwright/test'
import { readFileSync } from 'node:fs'
const code = readFileSync(
  new URL('../../backend/src/service/boss_delivery.js', import.meta.url),
  'utf8',
)
const greeting = '您好，我有 Rust 和 MySQL 开发经验，希望交流。'
async function phase(page: Page, phase: string, extra = {}) {
  return page.evaluate(({ code, args }) => new Function(code)(args), {
    code,
    args: {
      phase,
      job_id: 'current',
      job_title: '高级AI全栈工程师(J12115)',
      attempt_id: 'offline-attempt',
      greeting,
      quota_day: new Date(Date.now() + 8 * 3600 * 1000)
        .toISOString()
        .slice(0, 10),
      ...extra,
    },
  })
}
async function fixture(page: Page, mode = 'success') {
  await page.route('**/*', (route) =>
    route.fulfill({
      contentType: 'text/html; charset=utf-8',
      body: `
    <a class="btn-startchat" href="#">立即沟通</a>
    ${mode === 'old-toast' ? '<div role="alert">发送成功</div>' : ''}
    <div class="greet-boss-dialog" hidden><textarea class="input-area"></textarea><button type="send" class="btn-send" disabled>发送</button><div class="messages"></div></div>
    <script>window.sends=0;window.opens=0;
    document.querySelector('.btn-startchat').onclick=e=>{e.preventDefault();window.opens++;document.querySelector('.greet-boss-dialog').hidden=false};
    document.querySelector('textarea').oninput=()=>document.querySelector('.btn-send').disabled=false;
    document.querySelector('.btn-send').onclick=()=>{window.sends++;${mode === 'success' ? `let n=document.createElement('div');n.className='item-my';n.dataset.id='new-message';let t=document.createElement('span');t.className='text';t.textContent=document.querySelector('textarea').value;n.append(t);document.querySelector('.messages').append(n);` : mode === 'toast' ? `let n=document.createElement('div');n.setAttribute('role','alert');n.textContent='发送成功';document.body.append(n);` : ''}};
    </script>`,
    }),
  )
  await page.goto('https://www.zhipin.com/job_detail/current.html')
}
test('exact new outgoing greeting confirms once; disabled blank send button does not prevent filling', async ({
  page,
}) => {
  await fixture(page)
  expect((await phase(page, 'detail')).state).toBe('new')
  expect((await phase(page, 'open')).state).toBe('opened')
  expect((await phase(page, 'open')).state).toBe('blocked')
  expect((await phase(page, 'prepare')).state).toBe('prepared')
  expect((await phase(page, 'send')).state).toBe('dispatched')
  expect(await phase(page, 'receipt')).toMatchObject({
    state: 'sent',
    receipt: { kind: 'new_own_message', message_id: 'new-message' },
  })
  expect((await phase(page, 'send')).state).toBe('blocked')
  expect(
    await page.evaluate(() => ({
      sends: (window as any).sends,
      opens: (window as any).opens,
    })),
  ).toEqual({ sends: 1, opens: 1 })
})
test('click/input clearing or an old success toast never proves send success', async ({
  page,
}) => {
  await fixture(page, 'old-toast')
  await phase(page, 'open')
  await phase(page, 'prepare')
  await phase(page, 'send')
  await page.locator('textarea').fill('')
  expect((await phase(page, 'receipt')).state).toBe('waiting')
  expect(await page.evaluate(() => (window as any).sends)).toBe(1)
})
test('a generic success toast never proves the custom greeting was sent', async ({
  page,
}) => {
  await fixture(page, 'toast')
  await phase(page, 'open')
  await phase(page, 'prepare')
  expect((await phase(page, 'receipt')).state).toBe('blocked')
  await phase(page, 'send')
  await page.locator('.greet-boss-dialog').evaluate((n) => n.remove())
  expect((await phase(page, 'receipt')).state).toBe('waiting')
})
test('existing outer conversation and old messages are not followed up', async ({
  page,
}) => {
  await fixture(page)
  await page
    .locator('.btn-startchat')
    .evaluate((n) => (n.textContent = '继续沟通'))
  expect((await phase(page, 'detail')).state).toBe('existing')
  expect((await phase(page, 'open')).state).toBe('blocked')
  await page
    .locator('.btn-startchat')
    .evaluate((n) => (n.textContent = '立即沟通'))
  await phase(page, 'open')
  await page.locator('.messages').evaluate((n, greeting) => {
    const row = document.createElement('div')
    row.className = 'item-my'
    row.textContent = greeting
    n.append(row)
  }, greeting)
  expect((await phase(page, 'prepare')).state).toBe('blocked')
  expect(await page.evaluate(() => (window as any).sends)).toBe(0)
})
test('wrong job, multiple buttons, manual chat drafts and security pages cause no send', async ({
  page,
}) => {
  await fixture(page)
  expect((await phase(page, 'detail', { job_id: 'other' })).state).toBe(
    'blocked',
  )
  await page
    .locator('.btn-startchat')
    .evaluate((n) => n.after(n.cloneNode(true)))
  expect((await phase(page, 'detail')).state).toBe('blocked')
  await page.goto('https://www.zhipin.com/web/geek/chat')
  await page.locator('.greet-boss-dialog').evaluate((n) => n.remove())
  await page.evaluate(() => {
    document.body.innerHTML =
      '<div class="chat-header"><a href="/job_detail/other.html">其他职位</a></div><textarea class="input-area">个人草稿</textarea><button class="btn-send">发送</button>'
  })
  expect((await phase(page, 'prepare', { owned_popup: true })).state).toBe(
    'waiting',
  )
  await expect(page.locator('textarea')).toHaveValue('个人草稿')
  await page
    .locator('.chat-header a')
    .evaluate((n) => n.setAttribute('href', '/job_detail/current.html'))
  expect((await phase(page, 'prepare', { owned_popup: true })).state).toBe(
    'blocked',
  )
  await page.goto('https://www.zhipin.com/web/passport/zp/security.html')
  expect((await phase(page, 'send')).state).toBe('blocked')
  expect(await page.evaluate(() => (window as any).sends)).toBe(0)
})

// Verified public detail layout: opening contact sends the platform default first.
async function startchatFixture(page: Page, mode = 'success') {
  await page.route('**/*', route => route.fulfill({ contentType:'text/html; charset=utf-8',body:`
    <body class="job-body-wrapper"><a class="btn-startchat" href="#">立即沟通</a>
    <div class="dialog-wrap startchat-dialog" hidden><div class="dialog-container"><div class="startchat-content"><div class="left">
      <div class="message"><ul class="message-list"></ul></div>
      <div class="edit-area"><textarea class="input-area"></textarea><div class="send-message disable">发送</div></div>
    </div></div></div></div>
    <script>
    window.opens=0;window.sends=0;window.model='';
    window.GeekChatCore={instance:{isInitialized:true,socketConnect:{broadcastManager:{strategy:{socketStatus:'CONNECTED',sharedWorkerClient:{isReady:true}}}}},proxyInstance:{},init:()=>{throw Error('adapter must not initialize SDK')}};
    window.appendMessage=(text,status='success')=>{const row=document.createElement('li');row.className='message-item';const state=document.createElement('span');state.className='status '+status;state.textContent=status==='success'?'已送达':'发送中';const content=document.createElement('p');content.className='text';content.textContent=text;row.append(state,content);document.querySelector('.message-list').append(row);return row};
    document.querySelector('.btn-startchat').onclick=e=>{e.preventDefault();window.opens++;document.querySelector('.startchat-dialog').hidden=false;window.appendMessage('很喜欢贵司的高级AI全栈工程师(J12115)，期待加入');e.currentTarget.textContent='继续沟通'};
    document.querySelector('textarea').oninput=e=>{window.model=e.target.value;document.querySelector('.send-message').classList.toggle('disable',!window.model)};
    document.querySelector('.send-message').onclick=()=>{if(document.querySelector('.send-message').classList.contains('disable'))return;window.sends++;
      ${mode === 'success' ? "window.appendMessage(window.model)" : mode === 'pending' ? "window.appendMessage(window.model,'sending')" : mode === 'wrong' ? "window.appendMessage('其他问候')" : ''};
      document.querySelector('textarea').value='';const toast=document.createElement('div');toast.setAttribute('role','alert');toast.textContent='发送成功';document.body.append(toast)};
    </script>` }));
  await page.goto('https://www.zhipin.com/job_detail/current.html')
}

test('new startchat default is followed by the frozen custom greeting exactly once', async ({page}) => {
  await startchatFixture(page)
  expect((await phase(page,'detail')).state).toBe('new')
  expect((await phase(page,'open')).state).toBe('opened')
  expect((await phase(page,'detail')).state).toBe('existing')
  expect(await phase(page,'prepare')).toMatchObject({state:'prepared',diagnostic:{layout:'startchat',platform_default:true}})
  await expect(page.locator('textarea')).toHaveValue(greeting)
  expect(await page.evaluate(()=>(window as any).model)).toBe(greeting)
  expect((await phase(page,'send')).state).toBe('dispatched')
  expect(await phase(page,'receipt')).toMatchObject({state:'sent',receipt:{kind:'new_own_message'}})
  await expect(page.locator('.message-item .text')).toHaveText(['很喜欢贵司的高级AI全栈工程师(J12115)，期待加入',greeting])
  expect((await phase(page,'send')).state).toBe('blocked')
  expect(await page.evaluate(()=>({opens:(window as any).opens,sends:(window as any).sends}))).toEqual({opens:1,sends:1})
})

for (const mode of ['toast-only','wrong','pending']) {
  test(`startchat ${mode} cannot count default text or generic success as custom delivery`,async({page})=>{
    await startchatFixture(page,mode)
    await phase(page,'open');await phase(page,'prepare');await phase(page,'send')
    expect((await phase(page,'receipt')).state).toBe('waiting')
    if(mode==='pending'){
      expect(await phase(page,'receipt')).toMatchObject({
        state:'waiting',reason:expect.stringContaining('平台仍显示“发送中”'),
        diagnostic:{outgoing_count:2,custom_match_count:1,custom_pending_count:1,custom_confirmed_count:0,custom_failed_count:0},
      })
      await page.locator('.message-item').last().locator('.status').evaluate(n=>n.className='status success')
      expect((await phase(page,'receipt')).state).toBe('sent')
    }
    expect(await page.evaluate(()=>(window as any).sends)).toBe(1)
  })
}

test('receipt separates unmatched, unconfirmed and failed custom messages without retrying',async({page})=>{
  for(const state of ['unknown','fail','failed','error']){
    await startchatFixture(page,'pending')
    await phase(page,'open');await phase(page,'prepare');await phase(page,'send')
    await page.locator('.message-item').last().locator('.status').evaluate((n,state)=>n.className='status '+state,state)
    const receipt=await phase(page,'receipt')
    expect(receipt).toMatchObject({
      state:state==='unknown'?'waiting':'blocked',
      diagnostic:{custom_match_count:1,custom_pending_count:0,custom_failed_count:state==='unknown'?0:1,custom_confirmed_count:0},
    })
    expect(receipt.reason).toContain(state==='unknown'?'缺少可确认的成功状态':'发送失败')
    expect(await page.evaluate(()=>(window as any).sends)).toBe(1)
  }
})

test('startchat waits for default delivery and respects disabled send classes',async({page})=>{
  await startchatFixture(page)
  await phase(page,'open')
  await page.locator('.status').evaluate(n=>n.className='status sending')
  expect((await phase(page,'prepare')).state).toBe('waiting')
  await expect(page.locator('textarea')).toHaveValue('')
  await page.locator('.status').evaluate(n=>n.className='status success')
  expect((await phase(page,'prepare')).state).toBe('prepared')
  for(const cls of ['disable','disabled']){
    await page.locator('.send-message').evaluate((n,cls)=>n.classList.add(cls),cls)
    expect((await phase(page,'send')).state).toBe('waiting')
    await page.locator('.send-message').evaluate((n,cls)=>n.classList.remove(cls),cls)
  }
  expect(await page.evaluate(()=>(window as any).sends)).toBe(0)
})

test('unrelated messages, manual drafts, replaced dialogs and stale attempts are never followed up',async({page})=>{
  for(const change of ['message','incoming','draft','replace','attempt']){
    await startchatFixture(page)
    await phase(page,'open')
    if(change==='message')await page.locator('.message-item .text').evaluate(n=>n.textContent='以前发送的问候')
    if(change==='incoming')await page.locator('.left').evaluate(n=>{const row=document.createElement('div');row.className='message-left';row.textContent='回复';n.append(row)})
    if(change==='draft')await page.locator('textarea').fill('本人草稿')
    if(change==='replace'){
      await phase(page,'prepare')
      await page.locator('.startchat-dialog').evaluate(n=>n.replaceWith(n.cloneNode(true)))
    }
    const result=await phase(page,'prepare',change==='attempt'?{attempt_id:'another-attempt'}:{})
    expect(result.state).toBe('blocked')
    expect(await page.evaluate(()=>(window as any).sends)).toBe(0)
  }
})

test('an already open manual startchat dialog cannot be adopted by a new delivery',async({page})=>{
  await startchatFixture(page)
  await page.locator('.startchat-dialog').evaluate(n=>(n as HTMLElement).hidden=false)
  expect((await phase(page,'detail')).state).toBe('blocked')
  expect((await phase(page,'open')).state).toBe('blocked')
  expect(await page.evaluate(()=>(window as any).opens)).toBe(0)
})

test('public detail waits for SDK initialization and proxy before establishing contact',async({page})=>{
  await startchatFixture(page)
  await page.locator('body').evaluate(n=>n.classList.add('job-body-wrapper'))
  await page.evaluate(()=>{const c=(window as any).GeekChatCore;c.instance.isInitialized=false;c.proxyInstance=null})
  expect(await phase(page,'ready')).toMatchObject({state:'waiting',diagnostic:{chat_ready:false,chat_initialized:false,chat_proxy_ready:false}})
  expect((await phase(page,'open')).state).toBe('waiting')
  expect(await page.evaluate(()=>(window as any).opens)).toBe(0)
  await page.evaluate(()=>(window as any).GeekChatCore.instance.isInitialized=true)
  expect((await phase(page,'ready')).state).toBe('waiting')
  await page.evaluate(()=>(window as any).GeekChatCore.proxyInstance={})
  expect((await phase(page,'ready')).state).toBe('new')
  expect((await phase(page,'open')).state).toBe('opened')
  expect(await page.evaluate(()=>(window as any).opens)).toBe(1)
})

test('startchat never clicks custom send until the initialized chat transport is ready',async({page})=>{
  await startchatFixture(page)
  await phase(page,'open')
  await page.evaluate(()=>(window as any).GeekChatCore.proxyInstance=null)
  expect((await phase(page,'prepare')).state).toBe('waiting')
  await expect(page.locator('textarea')).toHaveValue('')
  await page.evaluate(()=>(window as any).GeekChatCore.proxyInstance={})
  expect((await phase(page,'prepare')).state).toBe('prepared')
  await page.evaluate(()=>(window as any).GeekChatCore.instance.socketConnect.broadcastManager.strategy.socketStatus='DISCONNECTED')
  expect(await phase(page,'send')).toMatchObject({state:'waiting',diagnostic:{chat_connected:false,custom_dispatched:false}})
  await page.evaluate(()=>{const s=(window as any).GeekChatCore.instance.socketConnect.broadcastManager.strategy;s.socketStatus='CONNECTED';s.sharedWorkerClient.isReady=false})
  expect((await phase(page,'send')).state).toBe('waiting')
  expect(await page.evaluate(()=>(window as any).sends)).toBe(0)
  await page.evaluate(()=>(window as any).GeekChatCore.instance.socketConnect.broadcastManager.strategy.sharedWorkerClient.isReady=true)
  expect((await phase(page,'send')).state).toBe('dispatched')
  expect((await phase(page,'receipt')).state).toBe('sent')
  expect(await page.evaluate(()=>(window as any).sends)).toBe(1)
})

test('missing SDK is safely diagnosed and later disconnect cannot erase a confirmed message',async({page})=>{
  await startchatFixture(page)
  await page.locator('body').evaluate(n=>n.classList.add('job-body-wrapper'))
  await page.evaluate(()=>{const w=window as any;w.savedCore=w.GeekChatCore;w.GeekChatCore=undefined;w.secretFixture='private-sdk-config-never-log'})
  const waiting=await phase(page,'ready')
  expect(waiting.state).toBe('waiting')
  expect(JSON.stringify(waiting)).not.toContain('private-sdk-config-never-log')
  await page.evaluate(()=>(window as any).GeekChatCore=(window as any).savedCore)
  await phase(page,'open');await phase(page,'prepare');await phase(page,'send')
  await page.evaluate(()=>(window as any).GeekChatCore.proxyInstance=null)
  expect((await phase(page,'receipt')).state).toBe('sent')
})

test('background public detail cannot start a contact even with a ready SDK',async({page})=>{
  await startchatFixture(page)
  // Offline visibility fixture only; no browser identity or platform checks are changed.
  await page.evaluate(()=>Object.defineProperty(document,'visibilityState',{configurable:true,get:()=> 'hidden'}))
  expect(await phase(page,'ready')).toMatchObject({state:'waiting',diagnostic:{page_visible:false,chat_connected:true,chat_ready:false}})
  expect((await phase(page,'open')).state).toBe('waiting')
  expect(await page.evaluate(()=>(window as any).opens)).toBe(0)
  await page.evaluate(()=>Object.defineProperty(document,'visibilityState',{configurable:true,get:()=> 'visible'}))
  expect((await phase(page,'ready')).state).toBe('new')
})
