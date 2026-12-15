# Rust直接启动Chrome与CDP控制

账户浏览器服务于[统一流程](workflow.md)的登录、采集和首次投递；单独评分及候选预览不需要浏览器。采集、投递的业务步骤分离，共用同账户隔离与归属校验。

## 目的与边界

用户确认在ChromeDriver唤起的同一账户窗口中，手动搜索也进入security.html，因此增加浏览器启动方式的对照方案。macOS/Linux默认由Rust启动账户专属Chrome，通过浏览器原生CDP连接控制；ChromeDriver保留为显式回退模式。

这次改变启动与控制通道，业务后端、采集校验、MySQL模型和AI评分继续使用Rust。没有引入Java、Python、Node浏览器进程或新Rust依赖，也没有接入Patchright。没有修改navigator、UA、平台校验脚本或Cookie。它是兼容性对照方案，不保证Boss校验通过，也不说明已确定具体拦截信号。

## 使用与切换

1. 停止旧采集任务并退出旧Rust服务。关闭该账户旧Chrome窗口，避免同一profile同时被两种方式占用；日常浏览器无需关闭，不删除登录目录。
2. 重新cargo run。macOS/Linux未设置BROWSER_ENGINE时默认cdp，启动日志显示browser_engine="cdp"；启动本身不打开Chrome或访问Boss。
3. 管理端打开Boss账户浏览器。Rust按需启动Chrome，继续使用backend/data/browsers/<账户UUID>，读取真实登录状态，需要时由本人扫码。
4. 先在该窗口手动确认搜索是否正常。成功后再把每轮职位上限设为1，验证阶段一采集落库。若仍进入安全页，停止测试，保留现象供下一轮对照，不反复开启任务。
5. 需要回退时，在backend/.env设置BROWSER_ENGINE=webdriver，关闭该账户当前窗口后重启服务。不会在CDP失败后悄悄切回ChromeDriver。

| 参数 | 说明 |
|---|---|
| BROWSER_ENGINE | cdp或webdriver；macOS/Linux默认cdp，其他系统默认webdriver |
| CHROME_BINARY | 可选Chrome可执行文件；相对路径以backend为基准。macOS默认/Applications/Google Chrome.app/Contents/MacOS/Google Chrome，Linux默认google-chrome |
| CHROMEDRIVER_BINARY / WEBDRIVER_URL | 仅webdriver模式用于启动/连接驱动，保留原配置 |
| DATA_DIR | 继续作为账户目录根位置，默认backend/data |

直接启动目前支持macOS/Linux，需要桌面环境、ps和lsof。Windows可继续使用webdriver模式。不是后台服务器的无界面采集方案。

## 启动、归属与恢复

chrome_cdp.rs管理账户Chrome，cdp_transport.rs负责CDP传输，browser.rs保留原有登录与采集接口。Chrome仅在明确打开登录窗口、开启采集或首次投递时按需启动；GET状态、保存配置、评分和服务启动均不启动浏览器。

启动使用账户独立user-data-dir、明确的本机调试端口、首次运行提示参数及about:blank。端口从本机临时端口范围取得，不使用ChromeDriver创建会话、不传入enable-automation或remote-debugging-port=0，也不设置伪造UA/指纹初始化脚本。Chrome随后能否正常访问Boss仍由平台决定。

[Chrome官方说明](https://developer.chrome.com/blog/remote-debugging-port)要求Chrome136及以后使用非默认数据目录进行远程调试。本项目继续使用账户独立目录，不能接管日常Chrome默认profile，也不复制其中Cookie。

- 每个账户旁保存最大1KB的<账户UUID>.cdp.json，仅含启动PID和调试端口；Unix文件权限为0600，并通过临时文件替换。
- 恢复前使用ps核对该PID实际命令中的账户目录与本程序启动参数序列，使用lsof核对该进程确实拥有回环监听端口。仅有恢复文件或端口可连接不算归属成立。
- /json/version返回的WebSocket必须是同端口本机/devtools/browser/<标识>，不接受远程地址、用户信息、参数或不同端口；建立连接前再次检查进程归属。
- 同一进程内串行处理启动。再次打开已有窗口复用原进程和账户页面；没有Boss/空白页面时才新建账户窗口，不强制将原页面导航回首页。
- 归属无法确认、旧账户Chrome仍占用profile或切换引擎时旧窗口未退出，会明确报错，不删除锁文件、不抢占其他账户或日常浏览器。
- 关闭只作用于经过核验的账户Chrome；服务退出仅回收自身持有的子进程。登录目录继续保留。

## CDP页面控制

通过Target.getTargets选择该专属浏览器中的Boss/空白页面，使用Target.attachToTarget的flatten会话将Page/Runtime命令限定到该target。Browser和Target命令显式携带所需目标标识；不使用WebDriver的/session接口。

命令在连接内串行执行，每条使用独立递增ID；等待响应时忽略其他事件。命令失败或执行被取消后弃用该连接，恢复必须重新核对归属。单条命令最多15秒，连接初始化最多8秒；Chrome启动设置有限等待。原有任务总时长与停止机制继续约束采集。

不启用Runtime.enable/Console.enable，不修改网页console或performance。页面读取仍使用Runtime.evaluate，未完整复现Patchright的执行上下文策略。安全校验继续通过Page导航事件监听；未接入内部接口抓取、自动验证码处理或校验Cookie生成。

## 日志和错误

启动日志及/api/bootstrap、打开账户浏览器响应包含browser_engine。成功启动或恢复会记录browser_version；CDP命令只记录方法名，不输出参数、原始响应、完整URL查询参数或Cookie。

| 错误码 | 处理 |
|---|---|
| CHROME_START_FAILED | 检查Chrome路径、桌面环境、ps/lsof及该账户旧窗口是否已关闭 |
| CHROME_PROFILE_IN_USE | 关闭该账户旧窗口再重试，不删除profile |
| CHROME_RECOVERY_FAILED | 进程仍运行但无法恢复控制；关闭该账户窗口后重新打开 |
| BROWSER_CLOSED | 受控页面/连接关闭或断开，停止本轮后重新打开账户窗口 |
| CDP_CONNECT_TIMEOUT / CDP_TIMEOUT | 连接或命令超时，检查账户窗口；不重复自动搜索 |
| CDP_COMMAND_FAILED / CDP_INVALID_RESPONSE | 控制响应异常；不把它当作Boss封号结论 |

原有WEBDRIVER_*码仍用于回退模式及部分共用浏览器操作。Boss安全页与页面控制失败分别记录，人工处理规则见[安全校验流程](boss-verification.md)。

## 验证

- 单元模拟：实际启动独立本机模拟Chrome进程，验证同账户并发只启动一次、重连不导航、复制另一账户恢复文件不能跨账户接管、页面命令带正确会话、原始错误不泄露和退出回收。
- 本机真实Chrome：只在临时目录打开about:blank，验证启动、CDP读取、同窗口重连及关闭；确认该临时会话的navigator.webdriver为false，没有注入修改脚本。这个结果不能证明Boss会放行。
- 独立SQLite与模拟Chrome集成：验证管理端登录/复用、采集落库、安全页暂停、拒绝未恢复页面及人工继续，确认CDP模式不依赖ChromeDriver服务。
- 原ChromeDriver采集/评分流水线仍使用独立临时库回归。没有访问用户真实Boss账户或执行真实投递。

```sh
CHROME_CDP_SMOKE_BINARY='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' cargo test --manifest-path backend/Cargo.toml --lib installed_chrome_blank_page_smoke -- --ignored
cargo test --manifest-path backend/Cargo.toml --test native_pipeline native_collection_login_recovery_and_verification
```
