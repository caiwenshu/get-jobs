# Boss 安全校验与开源浏览器实现对照

本文是有日期的历史调研记录，外部源码、版本与现象均按当时核对范围理解。当前业务能力、投递状态与后续计划以[统一流程](workflow.md)为准；现已实现首次投递代码，真实平台仍需本人单个候选验收。

核对日期：2026年12月4日。以下保留ChromeDriver方案的源码与日志诊断；后续因用户确认同一受控窗口手动搜索也被拦截，已加入[直接CDP对照方案](chrome-cdp.md)。只在临时空白页测试过真实Chrome，没有发起真实职位搜索或投递，尚未确认新方式通过Boss校验。

## 已确认的现象与判断边界

本项目此前在当前账户上观察到：已登录首页→职位搜索→/web/passport/zp/security.html→网站自动重试→返回首页。这可以确认进入了Boss安全校验流程，但尚不能确定具体由访问频率、账号状态、网络出口或哪一项浏览器环境信号触发。安全校验与扫码登录有效性分别判断，也不能保证security.html一定显示可供人工操作的滑块。

登录页退回about:blank是另一类已知现象。参考项目的[Issue #256](https://github.com/loks666/get_jobs/issues/256)与[Discussion #250](https://github.com/loks666/get_jobs/discussions/250)包含相关报告，不能仅因都出现回退就认定与本次搜索安全页具有同一触发机制。

## 为什么普通浏览器正常，ChromeDriver窗口却进入校验

两者即使使用同一个Chrome程序，也不代表使用同一套浏览器环境或网站会话。当前可以确认的差异如下：

- 自动化控制：ChromeDriver的[Chromium源码](https://github.com/chromium/chromium/blob/main/chrome/test/chromedriver/chrome_launcher.cc)包含默认的enable-automation启动开关；本项目ChromeDriver分支创建新窗口时还显式传入remote-debugging-port=0。[WebDriver标准](https://www.w3.org/TR/webdriver2/#interface)定义了页面可读取的navigator.webdriver自动化状态。网站具备区分自动化环境的途径，但这不证明Boss本次只依据该字段作出判断。
- 账户数据目录：本项目按账户使用独立持久化profile，与日常Chrome的Cookie、本地存储等状态分开。[ChromeDriver官方文档](https://developer.chrome.com/docs/chromedriver/capabilities#use-a-custom-profile)说明user-data-dir决定使用的数据目录。因此日常浏览器可搜索，不代表程序账户窗口也已通过同样的安全检查；扫码成功也不能作为搜索校验通过的依据。
- 驱动行为：原方案使用ChromeDriver控制生命周期并通过CDP读取页面；参考版本则装配Patchright驱动。只关闭Runtime订阅尚未对齐其完整行为。新增的直接CDP也没有完整复现Patchright，具体差异仍需要有限样本验证，不能保证更换驱动即可解决。

用户提供的长地址包含反复嵌套的srcReferer和递增的_security_check，符合安全页重复回调、再次进入校验的现象；URL越来越长来自上一轮地址被继续编码放入参数，并非据此就能判定搜索关键词拼接错误。没有可靠的Boss官方说明可将code=37确定映射为封号、频率限制或某一项浏览器信号。

普通浏览器正常、自动化窗口异常，使浏览器控制环境及独立会话状态成为优先排查方向，仍不能排除访问节奏、网络出口等因素。本次补充核对了官方文档与当前源码；未取得当前窗口的可用实时诊断结果，不将默认启动行为写成当前会话的实测值。没有重放用户的安全校验地址、触发新搜索或更改运行参数。

## 通用反爬说明在本项目中的适用边界

本项目由Chrome加载Boss页面并执行网页脚本。原ChromeDriver分支由Rust的reqwest客户端连接本机驱动，新增CDP分支直接连接账户Chrome。不能把本次问题直接套用为requests未运行JavaScript、手工HTTP请求缺请求头或没有Cookie池。

重新核对此前保存的脱敏诊断记录：同一观察窗口内，/wapi/zpgeek/search/joblist.json出现7次HTTP200响应，进入security.html的导航出现7次，原因记录为scriptInitiated。这表明至少包含页面脚本发起的跳转，不能仅凭最终地址就把整条链路认定为HTTP302。该记录未保存响应正文，HTTP200不代表业务校验成功；也不能据此排除链路其他节点存在3xx响应。[CDP官方协议](https://github.com/ChromeDevTools/devtools-protocol/blob/master/json/browser_protocol.json)分别提供Network.requestWillBeSent.redirectResponse和Page.ClientNavigationReason用于描述这两类信息。

__zp_stoken__缺失、失效或被浏览器拒绝，可以作为待验证的会话假设，当前没有本账户证据支持将它写成根因。Cookie存在也不等于服务器接受其值。关于zp_talking的具体作用，以及人工验证后必然刷新指定Cookie并恢复访问，当前均未核实，不作为实现规则。

排查应关联步骤、脱敏地址、导航原因、HTTP状态及可安全读取的业务错误代码。若增加会话诊断，只记录必要Cookie是否存在、作用域是否匹配、是否过期及浏览器拒绝原因等摘要，不输出Cookie值、完整请求头、Set-Cookie、校验参数或原始响应。当前生产监听仍为Page事件，网络状态与Cookie摘要尚未接入，不能将这份规划当作现有日志功能。

命中安全页时暂停自动访问，按[人工处理流程](boss-verification.md)决定继续或停止。人工处理后仍需重新确认目标页面可用；若页面持续自行重定向，应记录为未通过校验，不以无限刷新、复制日常浏览器Cookie或伪造校验状态作为恢复方案。

## ChromeDriver运行日志与组件核对

2026年12月4日最新用户日志（下列时间为北京时间）确认：

| 时间 | 观察 |
|---|---|
| 22:23:54.741 | 账户首页读取到logged_in标记 |
| 22:23:54.893 | 程序发起一次职位搜索导航 |
| 22:23:54.985 | 当前页进入/web/geek/jobs |
| 22:23:56.611 | 观察到请求进入security.html，距搜索导航约1.7秒 |
| 随后数秒 | 安全页与搜索页之间反复跳转，来源为页面导航事件；没有再次发起搜索导航的步骤日志 |
| 22:24:03.308 | 任务进入人工等待状态 |
| 22:24:03.320 | Page.bringToFront失败，分类为受控页面/会话关闭或断开 |
| 22:24:11 | 用户Ctrl+C，任务取消 |

这次拦截发生在首个搜索阶段，尚未读职位详情或写职位入库。不能把本轮行为描述成“批量抓取后触发频率限制”，但历史访问状态等因素仍未排除。管理端/api/jobs、/api/tasks等请求访问的是本机管理服务，不是Boss职位接口，其轮询HTTP200不表示在重复抓取Boss。

本机只读版本检查：已安装Chrome为158.0.8127.108，backend/tools/chromedriver为158.0.8127.107。两者MAJOR.MINOR.BUILD一致，会话也已创建成功，没有明显的跨版本不匹配迹象；补丁号不同不能单独作为本次故障结论。版本选择依据见[ChromeDriver官方说明](https://developer.chrome.com/docs/chromedriver/downloads/version-selection)。这里核对的是本机安装版本，旧日志未记录会话实际使用的浏览器/驱动版本，不将它写成该历史会话的能力实测值。

该日志对应的实现通过ChromeDriver创建会话，再调用CDP的Runtime.evaluate读取默认执行上下文。连接后Runtime.disable不等价于从会话创建起就不启用该订阅，也不等价于参考项目的Patchright执行上下文与启动行为。本次日志无法确定Boss具体使用了哪一个信号；当前浏览器环境和独立会话的兼容性应优先验证，不能把ChromeDriver组件故障或账号封禁写成已证实原因。

Page.bringToFront故障发生在进入安全页之后，是后续页面控制问题，不能倒推为最初拦截原因。当前错误分类覆盖invalid session id、no such window及DevTools断开，不能仅凭WEBDRIVER_BROWSER_CLOSED断定整个Chrome进程已退出，或断定平台主动关闭了窗口。

暂停/继续实现解决人工接手和访问停止，没有验证浏览器控制环境已通过Boss校验。后续已保留Rust业务后端和数据模型，增加Rust直连CDP；当前只通过本机空白页与模拟采集验证。参考项目的Node/Patchright仍是另一条需要额外Node运行时的路线，本项目未接入。两者均不能保证平台放行，仍需真实账户手动基线确认。

## 参考源码版本

| 项目 | 核对版本 | 用途 |
|---|---|---|
| loks666/get_jobs | 634ae3826b88b654d1e83e11eaca33521b272682；核对时main仍指向此提交 | 用户最初给出的参考版本 |
| exception-coder/npe_get_jobs | 825ec87a2e4fa90122778a5baded4888bdb8527f | Issue #256中链接的开源分支，核对浏览器进程拆分方式 |
| Patchright | 官方README的当前说明 | 理解项目声明的驱动行为与兼容性范围；不作为Boss放行保证 |

之前仅把参考项目概括为普通Playwright浏览器实现不够完整：用户指定版本中已经包含Patchright驱动装配和加载逻辑，本次补齐了这部分核对。

## get_jobs实际如何处理

### 浏览器底层

[build.gradle.kts](https://github.com/loks666/get_jobs/blob/634ae3826b88b654d1e83e11eaca33521b272682/build.gradle.kts)使用Playwright Java 1.62.0，并提供装配patchright-core 1.62.1的任务。Java客户端通过指定驱动目录启动Node驱动，而非仅使用默认Playwright driver-bundle。

[PlaywrightManager.java](https://github.com/loks666/get_jobs/blob/634ae3826b88b654d1e83e11eaca33521b272682/src/main/java/com/getjobs/worker/manager/PlaywrightManager.java#L295-L335)创建持久化上下文，使用本机Chrome、可见窗口及专用数据目录；保持实际窗口视口，不另行伪造User-Agent。管理器优先查找Patchright驱动，找不到时会警告并退回官方驱动，不能只根据Java依赖名称判定实际运行引擎。

该启动配置也包含浏览器直连和自动化环境相关参数。[PlaywrightUtil.java](https://github.com/loks666/get_jobs/blob/634ae3826b88b654d1e83e11eaca33521b272682/src/main/java/com/getjobs/worker/utils/PlaywrightUtil.java)已移除旧的独立浏览器初始化与UA/stealth脚本注入方案。不能从讨论区任取一段旧注入脚本，认为它就是当前参考版本的完整方案。

[Patchright官方说明](https://github.com/Kaliiiiiiiiii-Vinyzu/patchright#patches)描述了Runtime/Console订阅、执行上下文与启动参数等方面的调整，并说明存在兼容性差异。单独关闭一次Runtime订阅不等价于完整复现这套驱动行为。项目作者关于检测效果的注释或宣传不是Boss官方承诺，也未在本账号上完成对照验证。

### 安全校验与人工继续

[Boss.java的校验处理](https://github.com/loks666/get_jobs/blob/634ae3826b88b654d1e83e11eaca33521b272682/src/main/java/com/getjobs/worker/boss/Boss.java#L1793-L1831)明确识别verify-slider、passport verify、passport security及security-check等路径。进入列表和岗位处理期间都会检查；命中后提示本人完成验证，再通过控制台输入继续。

这不是自动解决验证码。源码虽写有5分钟限制，但等待分支使用阻塞式System.in.read，超时检查不在该阻塞读取上，因此不能据此保证严格5分钟退出。Web管理端若实现人工接手，应采用可取消、有限等待及明确继续动作的状态流程，不能照搬标准输入等待。

### 职位读取与访问节奏

[Boss.java](https://github.com/loks666/get_jobs/blob/634ae3826b88b654d1e83e11eaca33521b272682/src/main/java/com/getjobs/worker/boss/Boss.java#L337-L375)在正常点击卡片时等待职位详情响应，从jobInfo等结构化字段读取职位标识和postDescription。它没有把公开详情页的DOM作为唯一数据源。

同一文件在导航与列表加载上设置超时和分层限次重试，按配置随机停顿，记录实际地址及列表结构。源码保留首页搜索交互路径，但USE_UI_SEARCH=false，正常路径仍为直接进入职位列表；不能把“必须先手动输入搜索”作为其默认方案。

## npe_get_jobs分支的不同路线

[浏览器进程README](https://github.com/exception-coder/npe_get_jobs/blob/825ec87a2e4fa90122778a5baded4888bdb8527f/node-services/recruitment-browser/README.md)明确将浏览器控制拆为仅监听本机的Node/Patchright进程，由业务后端调用。

[session-registry.js](https://github.com/exception-coder/npe_get_jobs/blob/825ec87a2e4fa90122778a5baded4888bdb8527f/node-services/recruitment-browser/src/runtime/session-registry.js)按平台及profile复用持久化Chrome会话。已存在会话再次打开时返回原会话，不强制重新导航初始页。[package.json](https://github.com/exception-coder/npe_get_jobs/blob/825ec87a2e4fa90122778a5baded4888bdb8527f/node-services/recruitment-browser/package.json)固定Patchright 1.60.2，要求Node 20及以上。

[Boss适配](https://github.com/exception-coder/npe_get_jobs/blob/825ec87a2e4fa90122778a5baded4888bdb8527f/node-services/recruitment-browser/src/platforms/boss/index.js)会等待可见登录/已登录标记，并监听正常搜索和推荐响应，只接收业务code为0的职位列表。这说明业务成功还需要检查响应内容，不能只看HTTP200。

该分支的列表description来自经验、学历、技能和标签摘要，不可直接当作本项目评分要求的完整JD。若参考其结构化采集方式，仍须补齐详情职责正文，并沿用本项目的职位归属和原文完整性校验。

## 与当前Rust实现的差异

| 方面 | 参考实现 | 当前项目 |
|---|---|---|
| 浏览器控制 | Playwright客户端加载Patchright驱动；分支直接使用Node/Patchright | 默认Rust直接启动Chrome/CDP，保留ChromeDriver回退 |
| 持久化登录 | 专用Chrome profile | 已按账户UUID隔离并恢复，不应退回共享目录 |
| 浏览器环境行为 | 驱动层调整执行上下文、订阅与启动行为 | 直接CDP不启用Runtime/Console订阅；仍未完整对齐参考驱动行为 |
| 代理 | 主项目显式配置Chrome直连 | reqwest.no_proxy仅影响Rust到本机驱动的HTTP通信；Chrome本身没有对应的显式直连配置。这里只能确认差异，未确认它导致本次问题 |
| 数据源 | 正常浏览过程中的职位响应 | DOM与JobPosting内容；尚未接入职位响应捕获 |
| 人工校验 | 提示人工操作，控制台输入后继续 | Web端暂停、置前账户窗口、检查目标页面后继续；支持超时和停止，详见[处理流程](boss-verification.md) |
| 登录确认 | 分支等待可见登录/已登录标记 | 当前读取DOM标记；加载中、未确认与未登录仍需进一步细分 |
| 日志和停止 | 超时、次数限制、实际URL、错误提示 | 已有明确步骤、预期/实际页面、跳转监听、错误摘要和取消 |

这些差异表明下一步应优先验证浏览器控制层与页面状态机；新增日志能提供证据，但不能证明平台会放行。Rust语言和MySQL本身不是已经证实的触发因素。

## 后续验证与实施顺序

1. 在当前校验解除、本人手动搜索可正常使用的前提下建立基线。记录真实浏览器版本、控制引擎、启动方式与访问阶段；保留账户隔离和有限访问预算。
2. 仅对职位采集做1～3个职位的小样本对照，独立测试目录分轮执行，禁止两个引擎同时占用同一profile。区分普通手动浏览、现有ChromeDriver适配和参考驱动方式，不把一次成功视为唯一触发因素的证明。
3. 业务后端继续使用Rust。已实现直接CDP并通过空白页和模拟采集验证，真实Boss仍待验证。独立Node/Patchright进程保留为后续可评估路线，新增Node运行依赖，本项目尚未接入。
4. 稳定进入列表后，再考虑监听正常详情响应，核对职位ID与完整JD，衔接现有去重、黑名单、月薪过滤和评分缓存。
5. 已补充“等待人工验证/继续”、停止、等待超时与实际页面检查，保留原任务计数和预算。该恢复流程不替代浏览器控制层的兼容性验证，也不能以返回首页为充分条件。

本篇调研当时仅验证采集与评分，没有执行参考项目投递或伪造校验通过。当前已实现独立首次投递代码和离线测试；是否对真实账户发送仍由本人在候选核对后主动决定，范围见统一流程。
