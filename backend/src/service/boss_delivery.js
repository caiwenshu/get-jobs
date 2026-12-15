// Independent, phase-bound DOM adapter. Arguments contain only the frozen job/greeting.
// No navigation, cookie reads, synthetic network requests, attachments or HR replies.
const a = arguments[0];
const visible = n => !!n && !n.hidden && n.getClientRects().length > 0 && getComputedStyle(n).visibility !== 'hidden';
const text = n => (n?.textContent || '').replace(/\s+/gu, ' ').trim();
const norm = s => String(s || '').replace(/\s+/gu, ' ').trim();
const one = (root, selector) => { const nodes = [...root.querySelectorAll(selector)].filter(visible); return nodes.length === 1 ? nodes[0] : null; };
const jobId = raw => { try { return new URL(raw, location.href).pathname.match(/^\/job_detail\/([^/]+)\.html$/u)?.[1] || ''; } catch { return ''; } };
const url = new URL(location.href);
const failure = reason => ({state:'blocked', reason, path:url.pathname});
if (url.protocol !== 'https:' || url.hostname !== 'www.zhipin.com' || /security|passport|login/u.test(url.pathname)) return failure('登录或安全验证页面，停止投递');
const desired = norm(a.greeting);
const dialogs = () => [...document.querySelectorAll('.greet-boss-dialog, .startchat-dialog')].filter(visible);
const disabled = n => !n || n.disabled || n.getAttribute('aria-disabled') === 'true' || n.classList.contains('disabled') || n.classList.contains('disable');
// The public-detail dialog appends a local "sending" row even before its chat
// event subscriber is installed. Read readiness only; never initialize the SDK,
// publish its private event, or call a transport/send method ourselves.
const chatReadiness = required => {
  const state = {chat_required:required,page_visible:document.visibilityState==='visible',chat_initialized:false,chat_proxy_ready:false,chat_worker_ready:false,chat_connected:false};
  if (!required) return {...state,chat_ready:state.page_visible};
  const core=window.GeekChatCore,instance=core?.instance;
  const strategy=instance?.socketConnect?.broadcastManager?.strategy;
  state.chat_initialized=instance?.isInitialized===true;
  state.chat_proxy_ready=!!core?.proxyInstance;
  state.chat_worker_ready=strategy?.sharedWorkerClient?.isReady===true;
  state.chat_connected=strategy?.socketStatus==='CONNECTED';
  return {...state,chat_ready:state.page_visible&&state.chat_initialized&&state.chat_proxy_ready&&state.chat_worker_ready&&state.chat_connected};
};
const readyResult = state => ({state:'waiting',reason:state.page_visible?'Boss聊天模块或连接尚未就绪，尚未点击发送':'Boss页面在后台或最小化，请保持账户窗口可见；尚未点击发送',path:url.pathname,diagnostic:state});
const legacyDetail = document.body.classList.contains('job-body-wrapper');
if (['open','send'].includes(a.phase) && a.quota_day !== new Date(Date.now() + 8*3600*1000).toISOString().slice(0,10)) return failure('北京时间日期变化，请重新校验投递额度');
const own = root => [...root.querySelectorAll('.item-my, .message-right, .message-item-right, [data-message-direction="outgoing"], .startchat-content > .left > .message > .message-list > .message-item')].filter(visible);
const bubble = n => text(n.querySelector('.text, .message-text, .text-content, .text-area') || n);
if (a.phase === 'detail' || a.phase === 'ready') {
  if (jobId(location.href) !== a.job_id) return failure('当前详情不对应本轮职位');
  const button = one(document, 'a.btn-startchat, a.op-btn-chat');
  if (!button) return failure('没有唯一的沟通按钮，页面可能已变化');
  const label = text(button);
  if (/继续沟通|已沟通/u.test(label)) return {state:'existing', reason:'Boss显示已有沟通，请本人继续跟进'};
  if (dialogs().length) return failure('已有沟通弹窗，请本人处理后再开启任务');
  if (label !== '立即沟通' || button.getAttribute('aria-disabled') === 'true' || button.classList.contains('disabled')) return failure('当前职位不能发起首次沟通');
  const readiness=chatReadiness(legacyDetail);
  if (a.phase==='ready'&&!readiness.chat_ready) return readyResult(readiness);
  return {state:'new', path:url.pathname,diagnostic:readiness};
}
if (a.phase === 'open') {
  if (jobId(location.href) !== a.job_id) return failure('发起沟通前职位页面发生变化');
  if (window.__getJobsDelivery?.attempt === a.attempt_id) return failure('本次首次联系动作已执行，不会重复点击');
  if (dialogs().length) return failure('发起联系前已有沟通弹窗，未点击');
  const button = one(document, 'a.btn-startchat, a.op-btn-chat');
  if (!button || text(button) !== '立即沟通' || button.getAttribute('aria-disabled') === 'true' || button.classList.contains('disabled')) return failure('沟通按钮状态改变，未点击');
  const readiness=chatReadiness(legacyDetail);
  if (!readiness.chat_ready) return readyResult(readiness);
  // Written BEFORE click. Losing this response is an uncertain send, never a retry.
  window.__getJobsDelivery = {attempt:a.attempt_id, job:a.job_id, opened:true, dispatched:false};
  button.click();
  return {state:'opened', path:url.pathname};
}
let marker = window.__getJobsDelivery;
if (!marker || marker.attempt !== a.attempt_id) {
  if (!a.owned_popup) return failure('当前页面缺少本次投递上下文');
  marker = window.__getJobsDelivery = {attempt:a.attempt_id, job:a.job_id, opened:true, dispatched:false};
}
if (marker.job !== a.job_id) return failure('页面投递上下文的职位不一致');
const currentDialogs = dialogs();
if (currentDialogs.length > 1) return failure('同时存在多个沟通弹窗，停止');
const native = currentDialogs[0] || null;
if (native && marker.dialog && marker.dialog !== native) return failure('本次沟通弹窗已被替换，请本人核验');
const startchat = native?.classList.contains('startchat-dialog');
const links = [...document.querySelectorAll('.chat-header a[href], .chat-top a[href], .chat-info a[href], .job-info a[href]')].filter(visible).map(n => jobId(n.href)).filter(Boolean);
// A new native dialog is causally bound to the job detail. Full conversations need an explicit job link.
const bound = ((native || (a.phase === 'receipt' && marker.dispatched)) && jobId(location.href) === a.job_id) || (links.length > 0 && links.every(id => id === a.job_id));
if (!bound) return {state:'waiting', reason:'等待能够核对职位的沟通窗口', path:url.pathname};
const root = native || document;
const diagnostic = {layout:startchat?'startchat':native?'greet':'conversation',dialog_count:currentDialogs.length,custom_dispatched:!!marker.dispatched,...chatReadiness(!!startchat)};
const errorNodes = [...root.querySelectorAll('[role="alert"], .error-tip, .error-msg, .dialog-title')].filter(visible);
if (errorNodes.some(n => /上限|频繁|验证|限制|失败|账号异常/u.test(text(n)))) return failure('平台提示限制、失败或安全验证，请人工处理');
if (a.phase === 'receipt') {
  if (!marker.dispatched) return failure('尚未执行本次发送，不接受历史消息为回执');
  const messages = own(root);
  const matching = messages.filter(n => bubble(n) === desired);
  const failedState = '.send-fail,.send-error,.status.fail,.status.failed,.status.error,[data-status="failed"]';
  const pendingState = '.sending,[data-status="sending"]';
  const exact = matching.filter(n => !n.querySelector(`${failedState},${pendingState}`) && (!startchat || n.querySelector('.status.success')));
  Object.assign(diagnostic,{
    platform_default:!!marker.initialDefault,
    outgoing_count:messages.length,
    custom_match_count:matching.length,
    custom_pending_count:matching.filter(n=>n.querySelector(pendingState)).length,
    custom_failed_count:matching.filter(n=>n.querySelector(failedState)).length,
    custom_confirmed_count:exact.length,
    expected_chars:[...desired].length,
  });
  if (exact.length > marker.beforeExact) return {state:'sent', receipt:{kind:'new_own_message', path:url.pathname, message_id:exact.at(-1)?.getAttribute('data-id') || null,layout:diagnostic.layout,platform_default:!!marker.initialDefault,custom_verified:true}};
  if (root.querySelector(failedState)) return {...failure('平台消息显示发送失败，请到Boss核验；不会自动重发'),diagnostic};
  const reason = diagnostic.custom_pending_count > 0
    ? '已找到完整自定义问候，但平台仍显示“发送中”，尚未确认送达；请到Boss核验，不要直接重投'
    : matching.length > marker.beforeExact
      ? '已找到完整自定义问候，但缺少可确认的成功状态；请到Boss核验'
      : '尚未找到与本次自定义文案一致的新消息；默认问候或成功提示不算本次文案发送成功';
  return {state:'waiting', reason, path:url.pathname,diagnostic};
}
const input = one(root, 'div#chat-input.chat-input[contenteditable="true"], textarea.input-area');
if (!input) {
  const confirm = native && one(native, '.greet-boss-footer a.sure-btn');
  if (a.phase === 'prepare' && confirm && text(confirm) === '继续沟通' && !marker.confirmed) {
    marker.confirmed = true; confirm.click(); return {state:'waiting', reason:'已打开本次首次问候编辑区'};
  }
  return {state:'waiting', reason:'等待问候输入框', path:url.pathname};
}
const send = one(root, 'div.send-message, button[type="send"].btn-send, button.btn-send');
if (!diagnostic.chat_ready) return {...readyResult(diagnostic),diagnostic};
const mine = own(root);
const other = [...root.querySelectorAll('.item-friend, .message-left, .message-item-left, [data-message-direction="incoming"]')].filter(visible);
const exact = mine.filter(n => bubble(n) === desired && !n.querySelector('.send-fail, .send-error, .sending, [data-status="failed"], [data-status="sending"]'));
// This legacy first-contact dialog automatically sends one platform greeting on open.
// Only that exact, delivered default from THIS click may precede our custom text.
const platformDefault = startchat && norm(a.job_title) ? norm(`很喜欢贵司的${a.job_title}，期待加入`) : '';
const initialDefault = !!platformDefault && mine.length === 1 && bubble(mine[0]) === platformDefault && !!mine[0].querySelector('.status.success') && !mine[0].querySelector('.send-fail,.send-error,.sending,[data-status="failed"],[data-status="sending"]');
diagnostic.platform_default = initialDefault;
diagnostic.outgoing_count = mine.length;
diagnostic.incoming_count = other.length;
if (startchat && !other.length && (!mine.length || (mine.length === 1 && bubble(mine[0]) === platformDefault && !mine[0].querySelector('.send-fail,.send-error,.status.fail,.status.failed,[data-status="failed"]') && !initialDefault))) return {state:'waiting',reason:'等待本次平台默认问候送达；尚未发送自定义文案',diagnostic};
if ((mine.length && !initialDefault) || other.length) return failure('沟通区已有其他消息，不自动追加开场白，请本人核验');
if (!send || (a.phase === 'send' && disabled(send))) return {state:'waiting', reason:'发送按钮尚未就绪',diagnostic};
if (a.phase === 'prepare') {
  if (marker.dispatched) return failure('本次发送已触发，不会再次填写或发送');
  if (input.disabled || input.readOnly || norm(input.value ?? input.textContent)) return failure('沟通区已有草稿或输入框不可编辑，请本人处理');
  if (input instanceof HTMLTextAreaElement) Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(input,a.greeting);
  else input.replaceChildren(a.greeting);
  input.dispatchEvent(new InputEvent('input',{bubbles:true,inputType:'insertText',data:a.greeting}));
  marker.prepared = true;
  marker.dialog = native;
  marker.initialDefault = initialDefault;
  return {state:'prepared', path:url.pathname,diagnostic};
}
if (a.phase === 'send') {
  if (!marker.prepared || marker.dispatched || marker.initialDefault !== initialDefault || norm(input.value ?? input.textContent) !== desired || !desired || [...a.greeting].length > 200) return failure('问候内容或本次发送状态变化，停止');
  marker.beforeExact = exact.length;
  marker.dispatched = true;
  send.click();
  return {state:'dispatched', path:url.pathname,diagnostic};
}
return failure('未知投递阶段');
