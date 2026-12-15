# 运行与配置

本篇环境变量和开发工具要求适用于Web版。macOS桌面版不读取backend/.env，自动管理本机端口、SQLite和浏览器路径，API Key在页面保存到SQLite；安装和数据目录见[桌面版说明](desktop-plan.md)。业务配置与账户覆盖规则共用。

桌面故障资料在“AI与评分规则 → 故障诊断”导出。GET /api/desktop返回diagnostics_available；POST /api/desktop/diagnostics/export经页面令牌校验后唤起原生保存对话框，返回saved/cancelled/path/event_count/truncated回执。该接口仅桌面模式启用，不把整份内容返回页面，也不修改业务数据。普通日志与可分享元数据分开保留，详见[开发及诊断](desktop-diagnostics.md)。

使用顺序和最新要求以[统一流程](workflow.md)为准。现有配置可以设为总分70、核心技能覆盖率50%；代码未配置回退值仍是80/70。可编辑精简资料、独立AI整理任务尚在规划，不存在可用的env开关或现成接口。

AI密钥统一从页面新增和更新，连接参数与实际密钥在同一表单、同一配置行保存；旧.env密钥不再读取。SQLite配置表、账户覆盖及升级操作见[页面密钥管理](ai-keys.md)。

## 环境

Rust稳定工具链、Node.js22.13+、pnpm11及桌面Chrome；SQLite随程序内置。macOS/Linux默认由Rust直接启动Chrome并连接CDP，需要ps/lsof；选择webdriver模式时才需要匹配的ChromeDriver。用户在Boss账户配置页打开登录窗口，后端按需启动或恢复账户浏览器。服务启动时不打开浏览器、不访问Boss。切换与平台限制见[直接CDP与回退](chrome-cdp.md)。

复制 `backend/.env.example` 为 `backend/.env` 后配置。后端从该文件加载，已有系统环境变量优先，不依赖启动命令的工作目录；运行参数由`Settings::from_env()`统一解析和校验：

| 环境变量 | 说明 |
|---|---|
| DATABASE_URL | 可选 `sqlite://./data/jobs.sqlite3`；缺省使用DATA_DIR/jobs.sqlite3，相对路径以backend为基准；拒绝旧MySQL地址 |
| DATABASE_MAX_CONNECTIONS | 连接池上限，默认8，允许1～100；全部Repository共用 |
| DATABASE_ACQUIRE_TIMEOUT_SECONDS | 获取连接超时，默认5秒，允许1～120秒 |
| BIND_ADDR | 默认127.0.0.1:8080，只允许回环地址 |
| BROWSER_ENGINE | cdp或webdriver；macOS/Linux默认cdp，其他系统默认webdriver；不自动降级 |
| CHROME_BINARY | 可选Chrome可执行文件，macOS默认本机Google Chrome，Linux默认google-chrome；相对路径以backend为基准 |
| WEBDRIVER_URL | 回退模式使用，默认http://127.0.0.1:9515；只允许本机HTTP |
| CHROMEDRIVER_BINARY | 回退模式可选，指定本机已安装驱动；相对路径以backend为基准，默认查找backend/tools再查PATH |
| DATA_DIR | 账户浏览器数据根目录，默认backend/data；相对路径以backend为基准，绝对路径保持原样 |
| AI_API_KEY | 已停用，可从旧 `.env` 删除；实际密钥在页面“修改 AI 配置”中一并保存，旧变量不会自动导入 |
| RUST_LOG | 默认可用get_jobs=info |

Web和桌面共用SQLite。首次启动自动创建17张业务表，已有SQLite事务升级并保留历史，不需要Compose、账号密码或手动建库。旧.env仍为MySQL地址时明确拒绝启动，先按[历史迁移](developer-data.md)导入，再删除或修改DATABASE_URL，避免误用空库。

## 前端与启动

在frontend执行 `pnpm install --frozen-lockfile`、`pnpm build`；在backend执行 `cargo run --locked`，或从项目根目录执行 `cargo run --manifest-path backend/Cargo.toml --locked`。生产静态页面从同级frontend/dist读取，由Rust提供。开发时在backend运行Rust，在项目根目录的另一个终端运行 `pnpm --dir frontend dev`，Vite将/api代理到本机8080。

项目packageManager固定pnpm11.5.1。若本机pnpm主版本不同、提示依赖store不一致，使用`corepack pnpm@11.5.1 --dir frontend install --frozen-lockfile`及`corepack pnpm@11.5.1 --dir frontend build`，无需改全局包管理器设置。

页面写入需要当前服务的页面令牌，重启后刷新页面；不要向外网暴露本实现，也不要将数据库/browser-data目录打包分享。

## 管理页面

1. 添加账户。名称用于区分本机配置，实际登录身份由扫码账号决定。
2. 在Boss账户页按城市、省份或拼音搜索并选择城市，无需填写城市编号；逐条添加搜索关键词。薪资像城市一样选择名称：不限、3K以下、3-5K、5-10K、10-20K、20-50K、50K以上，不再填写两个金额。采集时从Boss当前页面读取所选薪资档位的编码；旧自定义范围保留，明确选择新档位并保存才替换。读取详情后、评分前及投递前仍按月薪区间交集复核，包含边界。填写采集数量、滚动次数、随机访问间隔和时长后保存。每日投递上限用于独立首次投递任务，不限制采集/评分。
3. 在账户配置页点击扫码登录，后端按所选引擎唤起该账户专属Chrome；扫码后管理端每3秒自动更新状态，也可手动检查。
4. 在工作台开启采集。会话丢失时自动恢复该账户profile并检查实际登录；未登录或需安全验证时保留窗口供本人操作，完成后重新开启。失败查看页面提示或任务事件；完成后检查职位ID和完整JD。
5. 为同一账户保存简历正文，或导入文字版PDF、UTF-8 TXT/Markdown并核对。PDF最大10MB、30页，扫描件需先OCR；可另填熟悉技术与技术实践，独立于正文保存并参与匹配。已有库先手动执行新增字段SQL，见[技术补充](resume-skills.md)及[简历导入](resume-import.md)。
6. 在“修改 AI 配置”中填写服务商的AI基础地址、模型名、API Key、批量大小与超时，一次保存。例如OpenAI为https://api.openai.com/v1，DeepSeek为https://api.deepseek.com；不要填写完整/chat/completions路径，后端会追加。模型必须支持Chat Completions和JSON对象返回；不支持的服务会明确失败，详见[AI响应与诊断](ai-transport.md)。
7. 测试已保存AI配置会发送少量固定测试文本，不发送个人简历。
8. 设置权重、门槛和有效月数，再开启批量评分。实际评分会把该账户简历与JD发送给所配置的AI服务。
9. 职位页查看分项依据、差距、硬性条件与问候草稿；不会发送消息。
10. 在独立“职位投递”页检查本轮候选、问候和额度，展开未入选职位的排除原因；主动开启才发送。招聘者缺失需补采，新增账本表或仅调门槛无需重评。

按本次要求，在全局规则表单保存threshold=70、minimum_core_coverage=50；若账户开启独立评分，须修改该账户的覆盖值。保持权重40/25/20/10/5即可，技能覆盖50%不是技能权重50。薪资与硬条件继续独立生效，历史审计显示当时门槛，当前候选按最新值判断。保存不会自动请求AI或发送。

在账户表单打开“单独配置AI”或“单独配置评分”，即可填写独立参数；关闭开关并保存恢复继承。HTTP内部仍使用ai_override/rules_override字段，用户无需编辑JSON。修改全局配置不影响已设置独立覆盖的账户。页面说明见[管理端界面](ui.md)。

城市字典从Boss公共城市响应生成本地快照，本次373个城市及全国选项。需要更新时手动执行`cargo run --manifest-path backend/Cargo.toml --locked --bin sync_boss_cities`，再构建前端；不会在打开页面或启动服务时自动请求。编号和数量说明见[平台字典](platform-dictionaries.md)。

SQLite初始化和升级由程序管理。详见[月薪过滤](monthly-salary.md)。

2026年12月8日的搜索前薪资筛选复用已保存的salary_min_yuan/salary_max_yuan，没有新增字段；已具备这两个字段的库无需执行升级SQL。重启后端并刷新管理端后，新采集任务生效，不修改正在执行的任务快照。

## API

GET `/api/bootstrap`返回页面令牌；后续POST/PUT/DELETE需`X-App-Token`，JSON正文，Host为localhost/127.0.0.1。

成功响应沿用现有结构。业务错误保留`error`字符串并增加`code`、`request_id`，响应头含`X-Request-Id`。数据库故障返回503，详细原因查看服务端日志；页面继续显示可读错误。请求日志不记录正文或查询参数。

| 接口 | 行为 |
|---|---|
| GET/POST /api/accounts | 列表/创建账户 |
| PUT /api/accounts/:id | 更新账户配置 |
| POST /api/accounts/:id/login | 打开账户浏览器 |
| GET /api/accounts/:id/login-status | 读取登录/验证/忙状态 |
| POST /api/accounts/:id/browser/close | 无运行任务时关闭账户窗口，保留登录目录 |
| GET/POST /api/resumes | 按account_id列历史/保存新版本 |
| GET /api/resumes/:id/profile?account_id=… | 只读查看该账户/简历版本的AI精简资料与准备状态，不调用AI |
| GET /api/settings | 全局AI与规则，不包含真实密钥 |
| PUT /api/settings/ai、/api/settings/rules | 校验并保存配置 |
| POST /api/ai/test | 测试已保存全局模型连接 |
| GET/POST /api/blacklists | 按账户查看/添加 |
| DELETE /api/blacklists/:id | 移除规则 |
| GET /api/jobs?account_id=… | 最近1000条职位及匹配有效性 |
| GET/POST /api/tasks | 按账户查看/启动collect、score或deliver |
| POST /api/tasks/:id/stop | 停止在途任务 |
| GET /api/tasks/:id/events | 最近200条任务事件 |
| GET /api/stats?account_id=… | 北京时间当日去重统计 |
| GET /api/delivery?account_id=… | 本地候选、实际问候、额度、最多100条逐职位排除原因和最近200条投递历史；不会访问Boss或AI |
| POST /api/delivery | account_id：冻结当前达标候选并手动启动一轮首次投递 |
| POST /api/delivery/:id/resolve | account_id、sent布尔值：任务结束后人工核验未知结果，不触发发送 |

评分任务每轮最多处理1000条需要新评分的职位，采用键集分页越过有效缓存；超出部分下轮继续。前端列表当前展示最近1000条，未实现完整检索分页。历史评分仍保存在SQLite，页面展示职位最近评分及是否属于当前版本。

## 排错

- 启动连库失败：检查SQLite文件路径、目录写权限和磁盘空间；若仍为旧MySQL地址，先完成历史迁移。
- 数据库结构不完整：启动会拒绝覆盖未知或缺表的库，请使用完整备份；不要手动导入旧MySQL SQL。
- 打不开Chrome：CDP模式检查Chrome路径、桌面环境、ps/lsof及对应账户旧窗口；webdriver模式另检查驱动版本。关闭该账户旧窗口后重新打开，保留登录目录。
- 浏览器关闭后：点击开启采集会使用保留的专属profile恢复，也可主动打开登录窗口；仍需实际验证登录是否有效。
- 登录判断失败/没有职位：先人工查看页面是否有结果、验证码或新版布局，再调整只读选择器，不把空结果当成功。
- 采集运行但jobs为空：查看采集任务事件和job_task日志；HTTP200轮询不代表采集成功。重点区分搜索页跳回首页、无卡片、详情跳回首页和JD不完整。新版列表在展开详情中直接落库；详情归属无法核对时停止，详见[采集进度和排错](boss-collection.md#进度和排错)。
- 自动化执行到哪一步：按task_id筛选browser_step/browser_navigation/browser_page，比较expected_state、expected_url与actual_url；失败时检查step_id和parent_step_id。日志等级、字段和示例见[浏览器日志](browser-logging.md)。
- AI 400/401等：核对模型、基础地址、环境变量和JSON支持；错误不会回显服务商正文或密钥。
- AI引文错误：查看score_failed事件；修改简历内容或模型后重新评分，成功历史不删除。

### 管理端唤起与故障提示

主动打开登录窗口的入口是POST /api/accounts/:id/login；开启采集的POST /api/tasks（kind=collect）也会按需恢复该账户窗口。二者共用账户锁。CDP模式直接准备账户Chrome与原生连接，具体步骤见[直接CDP](chrome-cdp.md)；以下驱动安装和WEBDRIVER_*故障说明用于回退模式。GET登录状态、保存配置、独立评分和服务启动均不启动驱动或浏览器。

首次部署安装Chrome和匹配驱动即可：优先读取CHROMEDRIVER_BINARY，其次backend/tools/chromedriver，最后PATH。文件不随业务数据库保存。驱动目录与登录profile独立：backend/tools存程序，backend/data/browsers/<账户UUID>保存登录状态。不要删除profile来处理驱动问题。

| 故障码 | 含义与处理 |
|---|---|
| CHROME_START_FAILED / CHROME_PROFILE_IN_USE / CHROME_RECOVERY_FAILED | 直接CDP启动/归属/恢复异常；检查Chrome可执行文件及该账户旧窗口，不删除profile |
| BROWSER_CLOSED / CDP_CONNECT_TIMEOUT / CDP_TIMEOUT / CDP_COMMAND_FAILED / CDP_INVALID_RESPONSE | 原生CDP连接或命令异常；先停止任务再重新打开账户窗口，不能据此判定Boss封号 |
| WEBDRIVER_NOT_INSTALLED | 部署缺少驱动；安装匹配版本到backend/tools或设置CHROMEDRIVER_BINARY |
| WEBDRIVER_START_FAILED / WEBDRIVER_START_TIMEOUT | 自动启动失败或超时；检查驱动可执行权限、系统架构和端口 |
| WEBDRIVER_NOT_READY | 已有驱动暂未就绪；稍后重试，不重复创建进程 |
| WEBDRIVER_UNAVAILABLE | 驱动连接中断；在管理端重新点击扫码登录 |
| WEBDRIVER_VERSION_MISMATCH | Chrome和驱动不兼容；更新部署依赖 |
| WEBDRIVER_PROFILE_IN_USE | 旧账户窗口仍运行且无法核验恢复；关闭该账户旧窗口后重试，不删除profile |
| WEBDRIVER_CHROME_MISSING | 驱动找不到Chrome；部署时安装Chrome |
| WEBDRIVER_CHROME_EXITED | Chrome创建时退出或调试端口未建立；检查旧窗口、Chrome能否正常启动 |
| WEBDRIVER_RECOVERY_FAILED | 旧账户Chrome已核验，但窗口无法恢复；关闭该账户旧Chrome后重试 |
| WEBDRIVER_NAVIGATION_FAILED | 窗口已打开但未到达Boss页面；检查Chrome和网络后重试 |
| WEBDRIVER_PAGE_BLANK | Boss页面退回空白，不能视为等待扫码；重新打开账户浏览器，不循环刷新 |
| WEBDRIVER_SCRIPT_FAILED | 页面脚本读取失败；检查加载状态或页面结构，未继续采集 |
| BOSS_SECURITY_VERIFICATION_REQUIRED | 本轮捕获Boss安全校验导航，包括/web/passport/zp/security.html；返回首页仍保留原因，需在同一账户窗口人工处理后再主动开启 |
| WEBDRIVER_NAVIGATION_MONITOR_FAILED | 当前账户页面的跳转监听不可用；停止采集，重新打开账户窗口并检查ChromeDriver版本 |
| WEBDRIVER_INVALID_RESPONSE | 端口被其他服务占用或响应异常；检查WEBDRIVER_URL，不抢占端口 |
| WEBDRIVER_BROWSER_CLOSED | 账户窗口已关闭；在管理端重新扫码登录 |
| WEBDRIVER_TIMEOUT / WEBDRIVER_COMMAND_FAILED / WEBDRIVER_SESSION_FAILED | 检查Chrome页面、网络与部署依赖后重试 |

驱动只监听本机，HTTP请求绕过系统代理。后端记录和回显安全说明，不输出驱动原始message、stacktrace或用户路径。后端退出时先停止新浏览器唤起，关闭本服务会话，再回收自己启动的子进程；已经独立运行的驱动不由本服务终止。

### 账户窗口恢复

同一账户有可用窗口时，点击登录会恢复最小化窗口并置前；已登录或需人工验证时保留当前页面。待扫码的官方登录页也会复用，避免重复刷新二维码。不同账户使用不同profile与会话。控制页已关闭时清理内存引用，再次主动打开时重新核验并恢复；状态查询不会自动打开或关闭其他窗口。

管理端只检查当前选中账户，状态每3秒更新；请求失败不保留“已登录”的假定状态，切换账户会取消旧请求并忽略迟到结果。轮询只读取本机窗口DOM，不刷新Boss或搜索职位。点击“关闭账户窗口”前校验该账户没有运行任务，关闭后显示浏览器未打开，登录数据仍在profile中。人工关窗也会在下一次状态检查识别。下次主动开启采集时自动恢复并验证；独立评分不依赖浏览器。

采集启动不能只检查内存中的Driver是否存在：后端重启会丢失该引用，但不代表Boss登录已过期。启动时先复用可用会话；控制页关闭或驱动断开时核验并恢复账户专属窗口；新窗口为空白页时仅主动进入一次官方登录入口以验证保留的登录状态。实际状态为logged_in才创建采集任务。login_required时提示扫码，verification时保留验证页面并提示本人处理，两者均不创建任务。恢复错误、超时或页面持续空白原样报错，不循环刷新、不以profile文件存在作为已登录凭据。

异常退出可能留下仍占用profile的Chrome。再次点击“扫码登录”或开启采集时，不直接再开一个同目录窗口：

1. 查找本机恢复记录或profile内DevToolsActivePort，以CDP读取浏览器启动参数，要求user-data-dir与当前账户目录完全一致；端口复用、其他账户及无法核验的窗口均不接管。
2. 驱动与会话仍有效时恢复原会话；驱动已换进程或会话失效时，以ChromeDriver的debuggerAddress接管已核验的原窗口。若Chrome只剩后台进程、没有任何页面，重新核验目录后先用CDP创建可见空白窗口，避免驱动持续等待页面。窗口准备最多等待5秒，失败返回WEBDRIVER_RECOVERY_FAILED。正常页面导航及读取仍通过WebDriver完成。官方接口说明见[ChromeDriver capabilities](https://developer.chrome.com/docs/chromedriver/capabilities)与[CDP Target](https://chromedevtools.github.io/devtools-protocol/tot/Target/)。
3. Unix旧版没有恢复文件且DevToolsActivePort丢失时，仅检查该profile的SingletonLock所指进程，用ps核对目录、lsof寻找本机监听端口，再做同样的CDP核验。缺少系统工具或核验失败时不强行接管。
4. 检测到该账户目录仍被占用而无法恢复时，返回WEBDRIVER_PROFILE_IN_USE，用户关闭该账户旧窗口后再试；不清空profile、不移除Chrome锁、不终止无关浏览器。

恢复文件为DATA_DIR/browsers/<账户UUID>.browser.json，独立于profile，仅保存本机调试地址、驱动地址及会话ID，不复制Cookie、简历或对话。通过临时文件原子替换，Unix权限0600；写入失败会记录安全提示但不关闭已连接窗口。关闭本服务会话成功后，仅清理对应会话的恢复文件，登录目录保留。此文件是内部运行信息，管理端无需填写JSON。Windows使用恢复文件和DevToolsActivePort，不执行Unix进程补查。

连接或重连账户会话后先关闭Runtime事件订阅。ChromeDriver继续管理窗口生命周期；导航使用Page.navigate，页面读取使用Runtime.evaluate，不再使用依赖上下文事件的execute/sync。导航会等待新文档提交及可读状态，避免把上一职位的DOM当作新职位。此配置不修改网站脚本或登录校验逻辑。

登录入口直接进入https://www.zhipin.com/web/user/，连续观察5秒仍在Boss域名后返回browser_opened，表示页面已打开，未表示已登录。已复现的延迟退回about:blank会返回WEBDRIVER_PAGE_BLANK，其他域名返回WEBDRIVER_NAVIGATION_FAILED；停止本次操作，不循环导航。登录状态检查也拒绝把空白页标记成login_required。该校验不自动开启职位采集。

### 维护排错（非用户使用步骤）

可用curl --noproxy '*' http://127.0.0.1:9515/status查看状态。端口须与WEBDRIVER_URL一致。只有维护需要时才手动运行bash backend/scripts/start-chromedriver.sh；业务操作无需执行。自定义URL若含路径前缀，只支持复用已运行的兼容服务，自动启动使用根路径。
