# 功能、规则与开发说明

首次使用请先看[项目首页](../README.md)。本页保留完整功能、执行规则、数据库操作与文档索引。

个人私有部署的 Boss 求职辅助服务：维护资料 → 采集职位 → AI评分与生成个性化首次问候 → 人工核对 → 一键投递并留账。HR回复后的深入沟通、PDF附件和面试由本人在Boss推进。

Rust + Axum + SQLx；Web与macOS桌面版统一使用SQLite。前端沿用iot-saas的Vue 3、TypeScript、Vite、Ant Design Vue、Pinia和Vue Router。backend/、frontend/、desktop/位于同一级，具体设计在doc/。仅支持Boss，猎聘延期。

## 当前功能与最新要求

| 步骤 | 当前状态 |
|---|---|
| 基本信息 | 多账户隔离；账户、简历、AI、评分规则、抓取预算、月薪、黑名单与投递限额均可维护，展示与编辑分开 |
| 简历资料 | PDF/TXT/Markdown导入、正文编辑、熟悉技术与实践补充已实现；首次实际评分提取并缓存有效事实，“我的简历”可只读查看。**AI主动整理、人工编辑并启用精简资料尚待实现** |
| 职位采集 | Rust控制账户专属Chrome，保存职位标识、公司、招聘者、月薪、地点、完整JD及快照，不直接投递 |
| AI评分 | 使用已落库职位批量匹配，返回分项、总分、技能明细、理由、差距及每个岗位的首次问候，支持逐条审计和提示词版本 |
| 一键投递 | 主动启动达标候选，发送首次问候并保存去重、每日额度、回执和待核验记录；不自动代聊或发送附件 |

最新业务门槛按**总分≥70且核心技能覆盖率≥50%**理解，薪资和必需学历/专业、其他硬条件仍独立检查。“技能50”不是把技能权重改成50。通过现有规则表单保存70/50即可，仅改门槛不必重评；代码尚未配置时的回退值仍是80/70，已保存值和账户独立覆盖不会自动改写。

完整的现状、最新要求、差距、重新评分条件与后续顺序见[统一流程](workflow.md)；简历维护的新能力见[精简资料编辑规划](resume-profile-editor.md)。

工作台已显示当前账户的累计入库职位和累计投递成功，口径与清理后的保留规则见[累计统计](workbench-stats.md)。**macOS桌面版已接入Tauri、内置SQLite、随包Chrome、数据库密钥和业务备份**，复用相同采集/评分/投递规则；实现、构建和剩余验收见[桌面版说明](desktop-plan.md)。Web与桌面默认使用不同SQLite文件；旧MySQL数据使用一次性迁移工具保留。

## 执行规则

- 三阶段分别手动开启/停止，单账户同时只运行一个任务。不设每日定时，不在导入、保存、采集完成、评分完成或刷新页面时自动发送。
- 采集默认随机5～10秒，受单轮数量、滚动与时长预算限制，任务结束不自动重启。安全校验暂停并保留窗口，由本人处理后检查继续。
- 职位按账户＋平台职位ID去重；默认评分有效12个自然月，可在Web配置。简历、JD、权重、模型或实际提示词变化需要重新评分，有效评分继续复用。
- 核心技能由Rust按满足1、部分满足0.5、缺少证据0计算覆盖率，页面展示每项理由和原文；五维总分权重为技能40、职责25、相关年限20、行业10、学历资格5。
- AI给正分却未提供简历证据时保守计0，保留维度权重和技能分母；不适用标记的明确冲突按[一致性规则](ai-scoring.md#正分与证据适用标记冲突)核验校正，原始响应和校正原因保留审计。评分成功不等于达到投递要求。
- 已知的空附加说明education_checks_note:null不阻断评分，正式字段和证据仍严格校验，原始响应保留；见[兼容边界](ai-scoring.md#空说明字段的兼容边界)。
- 薪资像城市一样按Boss档位名称单选，保存后搜索前应用对应档位；旧自定义范围保留、跨档位共用单轮预算。读取详情后按月薪区间交集复核，包含边界：原期望25～45K时30～50K符合。启用过滤后，面议等无法确认的月薪不进入评分或候选；14薪不摊算。[规则与限制](monthly-salary.md)。
- 首次问候随评分按职位生成，最多200字，引用真实相关经历；投递时不再调用AI，不发送内部评分分析。同一招聘者本轮只选一个岗位。
- Boss公开详情可能先自动发平台默认问候，再由本次任务发送一次自定义文案；仅核实对应新消息才记成功，默认问候/通用成功提示不算。已有联系不自动跟进，详见[默认问候与自定义文案](delivery-plan.md#默认问候已发送但自定义文案未发送)。
- 投递会置前账户Boss窗口，并在首次联系前等待聊天模块初始化和连接就绪；自定义发送前再次检查，避免消息只显示在本地“发送中”。运行时请保持该窗口可见，详见[聊天就绪检查](delivery-plan.md#发送前等待聊天模块就绪)。
- 投递前复核公开详情，标题不混薪资、JD不混公司介绍、姓名不混在线标签；仅JD空白布局等价可复用评分，真实内容或招聘者变化仍停止。全部“未发送”的定位与本次恢复见[投递说明](delivery-plan.md#本轮全部未发送的读取误判)。
- 每日投递限额默认100，按北京时间自然日跨批次累计；待核验也占额度。历史联系、招聘者变化或结果未知均有独立检查，清理职位/评分不会清空投递账本。
- 简历事实缓存、技能实践补充和有效评分复用可减少重复请求；每批实际最多3个职位，明确输出截断会有限拆批。Token以服务商回报为准。

招聘者漏采已补充同职位核验后的姓名读取，并在投递页展示逐职位排除原因。旧空字段需要重新实际访问对应职位才能更新；**仅补招聘者信息无需重新评分**，不必清库。当前没有指定历史职位的批量补采按钮，详见[处理步骤](workflow.md#招聘者信息怎么修复)。

## macOS桌面版

首版面向macOS 13+；当前电脑构建Intel版本。安装包附带Rust业务服务、SQLite引擎、管理页面及专用Chrome，用户电脑无需安装Rust、Node.js、MySQL或Chrome。首次使用在页面配置AI及API Key、导入简历和扫码登录；仍需联网访问Boss和所选AI服务。

开发机构建（需要Rust、Xcode和Node.js/pnpm）：

```sh
pnpm --dir frontend install --frozen-lockfile
node desktop/scripts/build.mjs build
# 调试：node desktop/scripts/build.mjs dev
```

产物位于desktop/target/release/bundle/，个人数据库保存在macOS应用数据目录。应用不读取backend/.env，不改动现有MySQL库；详细安装、备份恢复、日志与签名边界见[桌面版说明](desktop-plan.md)。

日常仍可用Rust后端＋Vite热更新调试，发布前再验证SQLite桌面运行并打包。桌面版“AI与评分规则 → 故障诊断 → 导出诊断文件”可选择位置保存JSON，供使用者手动分享；包含版本、错误码、步骤和请求编号，不含原始日志或业务正文。开发/打包流程、保留范围和排错步骤见[桌面开发与诊断](desktop-diagnostics.md)。

开发者本人的真实评分、投递和关联历史通过[私人迁移工具](developer-data.md)单独保留到本机SQLite，不打进安装包。普通用户安装相同程序时仍从空数据开始；构建脚本检查资源清单及.app，阻止私人数据库、环境文件和简历进入发布包。

## Web版本地启动

需要Rust、Node.js 22.13+、pnpm 11和本机桌面Chrome，无需数据库服务。macOS/Linux默认Rust直连CDP，无需单独启动ChromeDriver；显式选择webdriver模式才需要匹配驱动。浏览器由管理端登录或采集/投递操作按需唤起。

```sh
# 可选配置见backend/.env.example；默认自动创建DATA_DIR/jobs.sqlite3
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
cargo run --manifest-path backend/Cargo.toml --locked
```

访问[本机管理端](http://127.0.0.1:8080)：保存Boss账户、简历、AI及规则 → 打开专属浏览器扫码 → 开启采集并检查字段 → 开启评分并检查依据/问候 → 查看候选排除原因 → 主动开启首次投递。建议每次适配更新后先用1个职位验证。

开发前端使用pnpm --dir frontend dev，访问[开发管理端](http://127.0.0.1:5173)。浏览器目录按账户隔离；窗口可在无任务时关闭，登录目录保留，下次主动操作恢复并核对实际登录。

## 数据库操作

Web与桌面共用[SQLite表定义](../backend/sql/get_jobs_sqlite.sql)，启动自动建库并事务升级，保留评分与投递账本。旧MySQL用户先做[完整私人迁移](developer-data.md)，不向SQLite执行旧MySQL升级SQL。备份恢复见[数据库](database.md)。

| 手动维护 | 说明 |
|---|---|
| 仅删除评分后重评 | [手动维护说明](reset-scores.md) |
| 删除简历、职位及评分后重新开始 | [手动维护说明](reset-resume-and-jobs.md) |

## 文档

AI实际密钥统一在页面保存，Web与桌面均不再读取AI_API_KEY环境变量，升级方式见[页面密钥管理](ai-keys.md)。

| 主题 | 文档 |
|---|---|
| 流程、最新要求与差距 | [统一流程](workflow.md)、[可编辑简历精简资料规划](resume-profile-editor.md) |
| 架构、代码与工程模板 | [架构](architecture.md)、[源码约定](../backend/src/README.md)、[iot-server对照](backend-template.md) |
| 运行与数据 | [配置及API](configuration.md)、[数据库](database.md)、[单轮数量和清理](collection-data.md) |
| 桌面与私人历史 | [桌面版](desktop-plan.md)、[开发与诊断导出](desktop-diagnostics.md)、[开发者真实评分与投递保留](developer-data.md) |
| 简历 | [导入](resume-import.md)、[事实提取与缓存](resume-profile.md)、[技术与实践](resume-skills.md) |
| 评分 | [计分规则](matching.md)、[核心覆盖率](core-skill-coverage.md)、[学历专业](education-matching.md) |
| 审计与排错 | [评分审计及提示词](ai-scoring.md)、[AI交互日志](ai-transport.md)、[任务职位关联](task-records.md) |
| 采集 | [职位/招聘者读取](boss-collection.md)、[月薪](monthly-salary.md)、[城市行业字典](platform-dictionaries.md) |
| 浏览器 | [CDP与回退](chrome-cdp.md)、[安全校验](boss-verification.md)、[步骤日志](browser-logging.md)、[开源实现对照](boss-browser-reference.md) |
| 投递、页面与验收 | [首次投递](delivery-plan.md)、[管理端](ui.md)、[验证记录](verification.md) |

## 验证

```sh
cargo test --manifest-path backend/Cargo.toml --locked --lib -- --test-threads=1
cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings
pnpm --dir frontend build
# 单独的空测试库，不能指向个人业务数据
cargo test --manifest-path backend/Cargo.toml --test pipeline -- --test-threads=1
```

模拟测试通过不代表真实Boss页面和模型判断已经验证；真实投递须本人检查单个候选、文案和平台结果。HR反馈同步、自动附件发送、定时任务和猎聘均未实现。

## 参考

- [loks666/get_jobs](https://github.com/loks666/get_jobs)及其[文档](https://loks666.github.io/get_jobs/)：功能、页面交互、已知异常与首次沟通方式；主要核对版本634ae3826b88b654d1e83e11eaca33521b272682。
- [get_jobs截图](https://github.com/loks666/get_jobs/tree/634ae3826b88b654d1e83e11eaca33521b272682/doc/imgs)：配置分组与视觉布局参考。
- [npe_get_jobs](https://github.com/exception-coder/npe_get_jobs)与[Patchright](https://github.com/Kaliiiiiiiiii-Vinyzu/patchright)：浏览器控制与会话复用调研，未接入运行依赖。
- [Oracle匹配说明](https://docs.oracle.com/en/cloud/saas/talent-management/faush/understand-suggested-candidates.html)、[SAP技能匹配说明](https://userapps.support.sap.com/sap/support/knowledge/en/3800994)、[Boss简历评估](https://cv.zhipin.com/resume-evaluate/)：历史评分维度调研入口。本项目分值与权重为自定义，不声称复现Boss企业端算法。

本仓库独立使用Rust实现，不运行或复制参考项目的Java/Python代码。引入外部代码或资源前须核对其对应许可证。
