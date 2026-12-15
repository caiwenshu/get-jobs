# Get Jobs

用 Rust 实现的个人求职助手：采集 Boss 直聘职位，结合简历进行 AI 匹配，审阅后再一键投递。

[快速运行](#快速运行) · [页面预览](#页面预览) · [使用流程](#使用流程) · [详细文档](doc/README.md)

**采集入库 → AI 评分与生成问候 → 人工核对 → 一键投递并留账**

支持 Web 私有部署和 macOS 桌面运行。目前仅支持 Boss 直聘，猎聘暂未实现。

## 功能

- **多账户配置**：账户独立登录，配置关键词、城市、薪资、黑名单和每日投递限额。
- **简历管理**：导入 PDF / TXT / Markdown，补充熟悉技术与项目实践，缓存 AI 提取的简历资料。
- **职位筛选**：采集职位后落库去重，先过滤薪资，再按技能、职责、年限、行业和学历进行匹配。
- **评分可追溯**：查看分项、核心技能覆盖率、原文证据和差距；逐条审计评分，维护提示词版本。
- **主动投递**：手动启动达标职位的个性化首次问候，记录发送状态、每日额度与去重信息。
- **本机保存**：Web 与 macOS 桌面版统一使用 SQLite；桌面版附带专用 Chrome，支持业务备份和诊断导出。

每个阶段分别启动或停止，不会搜索到职位就发送。总分、技能覆盖率、薪资及硬性条件均通过才进入候选；HR 回复后的沟通、附件简历与面试由本人在 Boss 推进。

## 页面预览

以下均为程序实际页面，使用虚构账户、示例公司与模拟评分、投递记录，不代表真实投递结果。

**求职工作台** · 查看累计数据、当日进度，分别开启采集、评分和投递。

![求职工作台：累计职位、投递统计和三阶段操作](doc/imgs/readme/workbench.png)

**职位匹配** · 查看分数、技能覆盖率及逐项原文依据。[查看技能证据明细](doc/imgs/readme/matching-details.png)。

![职位匹配：岗位列表、匹配分数和核心技能门槛](doc/imgs/readme/matching.png)

**评分审计** · 逐条核对评分，查看历史输入输出与提示词版本。

![评分审计：历史评分、模型、提示词版本和人工核查状态](doc/imgs/readme/score-audit.png)

**职位投递** · 核对个性化问候、剩余额度与发送记录，再主动启动。

![职位投递：候选文案、每日额度与历史发送状态](doc/imgs/readme/delivery.png)

## 快速运行

### Web 私有部署

准备 Rust 稳定版、Node.js 22.13+、pnpm 11 和本机 Chrome（需桌面环境）。SQLite 随程序内置，无需数据库服务或手动建库。

```sh
# 可选：按 backend/.env.example 配置端口、数据目录和浏览器路径
# AI 连接与 API Key 在页面保存

pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
cargo run --manifest-path backend/Cargo.toml --locked
```

打开 <http://127.0.0.1:8080>，默认自动创建 `backend/data/jobs.sqlite3` 及空业务表，已有文件保留原数据。完整表定义只有 [get_jobs_sqlite.sql](backend/sql/get_jobs_sqlite.sql)，不需要逐步导入 SQL；AI 地址、模型和 API Key 在页面保存到数据库，无需配置 `AI_API_KEY`。旧 MySQL 用户先按[历史迁移](doc/developer-data.md)保留评分和投递记录。升级与日常开发方式见[运行配置](doc/configuration.md)和[完整说明](doc/README.md)。

### macOS 桌面版

支持 macOS 13+，使用本机 SQLite，无需安装 MySQL。源码构建需 Rust、Xcode、Node.js 和 pnpm：

```sh
pnpm --dir frontend install --frozen-lockfile
node desktop/scripts/build.mjs build
```

每次 `build` 自动递增补丁版本，并同步应用、后端和页面版本；`dev` 不递增。打包失败保留已分配的版本号，下次继续递增。

安装包输出到 `desktop/target/release/bundle/`，随包提供管理页面、Rust 服务和专用 Chrome。当前已验证 Intel Mac，Apple Silicon 仍待验证；包采用本机临时签名，尚未公证。安装与调试见[桌面版说明](doc/desktop-plan.md)。

## 使用流程

1. 添加 Boss 账户，配置关键词、城市、薪资、黑名单和投递限额。
2. 导入简历，补充技术与实践；在“修改 AI 配置”一次保存地址、模型和 API Key，再配置评分门槛。
3. 从管理端打开账户浏览器，手动扫码登录。
4. 开启职位采集，确认落库信息后，再开启 AI 评分。
5. 核对评分证据、候选职位与首次问候，主动开启一键投递。
6. 查看投递记录；结果待核验时先到 Boss 确认，HR 回复后由本人继续沟通。

建议首次先用 1 个职位验证。浏览器遇到平台安全校验时会暂停，由本人处理；工具不保证避免平台限制，也不保证匹配准确率或回复率。

## 文档

[完整功能与文档索引](doc/README.md) · [业务流程](doc/workflow.md) · [评分规则](doc/matching.md) · [评分审计](doc/ai-scoring.md) · [投递规则](doc/delivery-plan.md) · [诊断导出](doc/desktop-diagnostics.md)

技术栈：Rust / Axum / SQLx，Vue 3 / TypeScript / Vite / Ant Design Vue，SQLite，Tauri。

## 参考项目

- [loks666/get_jobs](https://github.com/loks666/get_jobs) 及其[项目文档](https://loks666.github.io/get_jobs/)：功能流程、页面交互和首次沟通方式的参考。

本项目使用 Rust 独立实现，不运行参考项目的 Java / Python 代码。请遵守平台规则，合理控制访问与投递频率。
