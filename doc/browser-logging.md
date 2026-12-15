# 浏览器自动化日志

日志对应[统一流程](workflow.md)的实际采集或首次投递步骤；评分在独立AI链路。仅补招聘者缺失时不应反复启动评分，先核对下列读取来源和职位身份结果。

日志用于回答：哪个账户、哪一轮任务、哪个窗口在执行哪一步，预期进入什么页面，实际停在哪里，以及失败原因。此功能不改变访问间隔、投递范围或平台校验规则。

## 主要日志

| event | 内容 | 默认级别 |
|---|---|---|
| browser_step | 步骤开始、成功、失败或中断，预期与实际状态、耗时、错误代码 | INFO；失败/中断为WARN |
| browser_navigation | 窗口请求跳转和实际导航，来源事件、前后地址、当前所属步骤 | INFO |
| browser_page | 地址、页面类型、文档状态或登录状态变化 | INFO；状态不变为DEBUG |
| browser_detail_fields | 标题/JD长度、正文来源、薪资原文/来源/选择器/编码与ID核对、解析月薪、面板信息；摘要变化时记录 | INFO |
| browser_detail_incomplete | 等待详情后字段仍不足，将由完整性门禁拒绝 | WARN |
| browser_salary_unavailable | 等待后仍无可核验薪资，保留待确认，不猜数字 | WARN |
| salary_check | 岗位原始薪资、解析上下限、期望上下限及区间交集匹配结果 | INFO |
| boss_salary_search_plan | 账户期望上下限、从当前页面读取并选中的薪资档位名称/编码及顺序 | INFO |
| browser_location_unavailable | 地点仍为空，记录来源与选择器，不以搜索城市代填 | WARN |
| browser_company_unavailable | 公司名称仍为空，记录来源与选择器，不使用职务或其他职位公司代填 | WARN |
| browser_recruiter_unavailable | 招聘者姓名仍为空；没有稳定标识时阻断投递，需实际补采，不通过AI猜姓名 | WARN |
| browser_close_requested / server_shutdown | 管理端关窗或后端退出的明确原因 | INFO |
| delivery_content_changed | 发送前真实变化字段列表、预期/实际JD长度、attempt_id和职位ID；此时未点击沟通 | WARN |
| delivery_recipient_mismatch | 招聘者差异字段、冻结/页面姓名长度、稳定标识是否存在、读取来源与选择器；此时未点击沟通 | WARN |
| boss_delivery_step | 首次联系/准备/自定义发送/回执的状态、页面路径与diagnostic布局、默认问候状态和消息数量；不打印消息正文 | INFO |

重复登录检查和底层ChromeDriver/CDP命令的开始/成功只记DEBUG，失败记WARN。命令日志仅记录方法名，例如Page.navigate或Runtime.evaluate，不记录脚本和参数。后台跳转监听继承job_task上下文，导航记录也能关联到同一任务。

服务启动日志记录browser_engine=cdp或webdriver；直接CDP成功启动/恢复时额外记录browser_version。原生通道的底层步骤为browser_command，回退通道为webdriver_command。连接方式和归属检查见[直接CDP与回退](chrome-cdp.md)。

## 字段

招聘者摘要为recruiter_chars、recruiter_source、recruiter_selector、recruiter_identity_match，来源为同职位核验后的组件/当前可见DOM、missing或job_mismatch。仅记录长度和白名单来源/选择器，不输出姓名、稳定ID、完整bossInfo对象或令牌。详情缺失可以先入库评分，投递页读取本地数据展示排除原因，不额外访问Boss。

`browser_detail_fields` 的公司摘要为 `company_chars`、`company_source`、`company_selector`、`company_identity_match`，分别表示名称长度、组件/DOM/JobPosting等来源、命中节点及职位归属核验结果。公司正文、招聘者姓名及职务不进入日志；未取得公司时可保存其他完整字段，后续重新采到相同职位再更新。

`browser_detail_fields` 的地点摘要为 `location_chars`（字数）、`location_source`（组件、DOM、JobPosting、缺失或标识冲突）、`location_selector`（命中节点）和 `location_identity_match`（组件与当前职位ID是否一致）。只记录来源和长度，不打印完整办公地址。缺少地点仍可保存其他完整字段，管理端显示“地点待确认”，后续重新采到同一职位时更新。

| 字段 | 解释 |
|---|---|
| account_id / task_id / kind | 账户、任务与collect/score/deliver类型；来自账户操作或job_task日志上下文 |
| browser_id | 本次浏览器诊断会话标识，用于关联连接、状态和步骤；不是登录令牌 |
| step / operation | 稳定步骤名称与中文说明 |
| step_id / parent_step_id | 本次步骤编号及父步骤编号；失败时可逐级追踪 |
| result | started、success、failed、interrupted |
| expected_state / expected_url | 当前步骤的目标与预期地址；unspecified表示该步骤没有指定地址 |
| actual_url / page_kind | 最后观察到的实际地址与home、job_list、job_detail、login、verification等页面类型 |
| ready_state / login_state | 已读取的文档和登录状态；navigating表示观察到新导航，unknown表示尚未读取或不可确认 |
| from_url / to_url / source / committed | 跳转前后地址、事件来源及是否已经发生导航；请求跳转时不提前修改实际地址 |
| duration_ms / error_code / error | 步骤耗时、可筛选的错误代码和安全说明 |

开始日志的duration_ms通常为0，结束日志记录完整步骤耗时。实际状态来自已有页面读取或导航事件的缓存，不为打印日志额外刷新页面；窗口已断开时可能保留最后地址，状态显示unavailable或browser_closed。每个步骤的success只表示该步骤完成，例如navigate成功表示文档已加载，不能代替后续搜索结果和JD校验。

## 步骤与成功条件

| step | 操作与成功条件 |
|---|---|
| ensure_webdriver | 驱动检查及按需启动，达到webdriver_ready |
| connect_browser | 恢复或创建账户窗口 |
| open_login / focus_window | 打开并确认Boss登录入口，恢复和置前窗口 |
| check_login | 读取地址、文档及登录状态；不表示一定已登录 |
| watch_navigation | 成功监听当前账户控制页的导航 |
| collect_jobs | 本轮采集总步骤，正常结束时至少一条职位保存成功 |
| prepare_salary_search | 读取并校验当前搜索页的薪资字典、映射期望月薪，达到salary_search_ready；未配置薪资时跳过 |
| open_search | 导航、随机等待并确认搜索结果，达到job_list_ready |
| read_job_cards / scroll_job_list | 读取有效列表卡片、滚动后等待加载 |
| open_job_card / wait_inline_detail | 点击列表卡片，并核对展开详情中的职位标识 |
| open_job_detail / read_job_detail | 进入旧版详情，读取并核对目标职位字段 |
| validate_job | 单独校验职位标识、链接、标题与JD；失败为BOSS_INVALID_JOB_DATA |
| save_job | 向SQLite提交职位、快照和浏览记录；与字段校验分开记录 |
| mark_job_closed | 记录已关闭职位的状态 |
| close_window / close_session | 关闭窗口或结束会话，保留账户登录目录 |

任务事件 `salary_search_prepared` 保存本轮选定档位，管理端显示“搜索薪资已准备”；`search_empty` 显示“当前搜索无职位”，表示已核验该关键词/档位成功返回空结果，继续下一项有限搜索。搜索开始日志同时记录keyword_index、search_index/search_count和salary_band，可关联实际选择顺序。档位缺失或异常会在prepare_salary_search失败，不继续不限薪资读取。

上述薪资摘要仅使用公开筛选编码、名称与金额；不导出整个Vue状态、请求响应或Cookie。判断空结果只返回布尔值，不输出页面内部的响应标识。校验中断提示包含关键词、城市和薪资档位，继续时三项都必须与原任务相符。

投递前内容变化的delivery_result除文字原因外，receipt_json保存phase=preflight、changed_fields及requires_rescore，区分标题/公司/薪资/地点/JD。JD空白布局等价不计真实变化，数字、词边界、标点或要求变动仍拦住。failed/“未发送”表示首个可能联系HR的动作之前已停止；历史记录不因恢复候选而改为已发送。

招聘者不一致额外保存delivery_recipient_mismatch任务事件，管理端显示“发送前身份核对”，可打开对应职位与评分。detail含phase=preflight、changed_fields、expected/actual公司与姓名、标识是否存在及reader来源摘要，message直接列出冻结和页面资料。可读姓名只在该账户任务记录中供核对，控制台仍只打印长度；不记录稳定招聘者标识原值、令牌或会话内容。若姓名混入活跃状态节点，可据此区分读取错误与真实换人，不一概要求重新评分。

自定义编辑区填写成功时，delivery_greeting_prepared事件显示“自定义问候已填写”，保存attempt_id、match_id、文案长度及diagnostic，不代表已经发送。diagnostic的layout区分startchat/greet/conversation；platform_default表示本次已核验平台默认问候，custom_dispatched、outgoing_count/incoming_count仅为布尔与数量。成功回执须为与冻结文案一致的新消息，receipt保存custom_verified=true；默认问候或通用“发送成功”提示不满足该条件。回执不明时仍为unknown，不能据文案快照推断已发送。

receipt阶段额外记录outgoing_count、custom_match_count、custom_pending_count、custom_failed_count、custom_confirmed_count及expected_chars，均为数量/长度，不打印正文。分别区分未找到文案、已找到但发送中、消息失败、缺少成功状态和已确认。例如自定义文案匹配1条、发送中1条、成功0条会明确提示“平台仍显示发送中”，而非笼统的消息缺失。任务级错误同时带职位标题与该具体原因；15秒内没有可核验成功仍停止本轮，不把延长等待或继续批量当作发送成功。

ready为首次联系前的聊天就绪等待阶段，最多20秒，紧邻open再次检查。diagnostic新增chat_required、page_visible、chat_initialized、chat_proxy_ready、chat_worker_ready、chat_connected和chat_ready，全部为布尔；prepare/send也记录同样摘要。初始化未完成、连接未就绪和后台窗口会在动作前等待，reason明确尚未点击。SDK对象、配置、令牌、事件回调和消息正文不进入日志；代码不调用聊天SDK或其事件发布方法。读取完计分字段后聚焦窗口的focus_window日志可关联同一任务。

## 缩略示例

下面省略时间、模块、账户及任务上下文，地址均已去掉查询参数。

```text
INFO event="browser_step" step_id=42 parent_step_id=40 step="open_search" result="started" expected_state="job_list_ready" expected_url=https://www.zhipin.com/web/geek/jobs actual_url=https://www.zhipin.com/
INFO event="browser_navigation" step_id=42 step="open_search" from_url=https://www.zhipin.com/web/geek/jobs to_url=https://www.zhipin.com/web/passport/zp/security.html committed=true
WARN event="browser_step" step_id=42 step="open_search" result="failed" expected_state="job_list_ready" actual_url=https://www.zhipin.com/web/passport/zp/security.html login_state=verification duration_ms=8600 error_code="BOSS_SECURITY_VERIFICATION_REQUIRED"
```

这表示失败发生在“打开搜索并等待结果”，实际遇到安全校验。若之后网站返回首页，browser_navigation仍会记录，但本轮已记录的安全校验原因不会清除。

命中后任务会进入waiting_verification，browser_verification日志记录waiting/resumed，verification_required事件保存原失败步骤摘要。用户继续检查未通过时记录verification_pending，等待超时为BOSS_VERIFICATION_TIMEOUT；详见[安全校验处理](boss-verification.md)。等待期间不主动刷新或搜索，页面自身导航仍可能发生。

JD为空与数据库失败分别表现为：

```text
WARN event="browser_step" step="validate_job" result="failed" expected_state="valid_job_payload" error_code="BOSS_INVALID_JOB_DATA"
WARN event="browser_step" step="save_job" result="failed" expected_state="job_committed" error_code="DATABASE_ERROR"
```

字段校验还记录title_chars、jd_chars、minimum_jd_chars，不打印职位或简历正文。用户取消、服务关闭或任务超时导致在途步骤退出时，result为interrupted，任务错误代码进一步区分TASK_CANCELLED和TASK_TIMEOUT。

## 从哪里查看

默认RUST_LOG=get_jobs=info即可查看主要步骤。在相同task_id下找到首条失败步骤，按step_id查它的started记录，再按parent_step_id回溯父步骤。浏览器导航使用相同任务上下文；不要把管理端GET请求的HTTP200当作采集成功。

任务事件中的task_error.detail额外包含code及browser。browser保存最后失败步骤的预期状态、实际地址、耗时等摘要；cause保存同一父子调用链中的具体失败步骤。管理端打开该任务的事件即可查看，无需新增数据库表。

需要查看每次状态读取和底层命令时，在项目根目录运行：

```sh
RUST_LOG=get_jobs=info,get_jobs::service::browser_log=debug cargo run --manifest-path backend/Cargo.toml --locked
```

临时只看业务日志、减少成功HTTP轮询输出时，可使用：

```sh
RUST_LOG=get_jobs=info,get_jobs::common::request_log=warn cargo run --manifest-path backend/Cargo.toml --locked
```

日志中的地址仅保留协议、域名与路径，去掉用户名、密码、所有查询参数及fragment；不输出Cookie、密钥、简历/JD正文、原始响应或浏览器脚本参数。非法或非HTTP地址显示unknown，about:blank单独保留。页面数据结构异常时记录INVALID_PAGE_DATA，不复制异常载荷内容。
