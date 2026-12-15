# 统一 SQLite 数据库

Web 与 macOS 桌面版共用 SQLx/SQLite、17 张业务表和同一套事务、初始化与升级逻辑。正常运行不需要 MySQL 服务、数据库账号、Compose 或 SQLite 命令行。旧 MySQL 只用于一次性历史导入，见[历史数据](developer-data.md)。

## 文件位置与初始化

- Web 默认 `backend/data/jobs.sqlite3`；默认随 `DATA_DIR` 改变，允许用 `DATABASE_URL=sqlite://...` 指定文件。相对路径始终以 backend 目录为基准，与启动命令的工作目录无关。
- 桌面默认 `~/Library/Application Support/com.linggan.get-jobs/jobs.sqlite3`，不读取 backend/.env。
- 两种运行方式使用同一引擎，但默认文件不同，不持续同步。若显式指定同一文件，应选定一个任务执行入口。
- 当目标 `jobs.sqlite3` 不存在时，启动自动创建父目录、数据库文件和 17 张空业务表；文件已存在则读取原记录。若误删文件或改到新路径，得到的是全新空库，原评分和投递记录须从备份恢复，不会自动找回。目录不可写、文件损坏或初始化失败时启动报错，不会跳过数据库继续运行。
- 首次运行创建空库与业务表，版本存在 `PRAGMA user_version`。已有 schema 1/2 事务升级至 3，保留业务记录；不修改历史任务状态，不重评或重投。
- 未标记版本但已有表、较新版本或缺失业务表时拒绝覆盖。升级不通过时恢复完整备份，不向现有 SQLite 执行旧 MySQL SQL。

仓库只保留一份完整业务表定义：[get_jobs_sqlite.sql](../backend/sql/get_jobs_sqlite.sql)，含字段说明、索引、CHECK 和结构版本标记。Web 与桌面首次运行在事务中执行该文件；无需手动导入，也无需依次执行升级 SQL。不使用 SQLx 迁移账本，不再分发旧 MySQL 建库、升级或定向修复脚本。

## 结构与事务

| 表 | 内容 |
|---|---|
| accounts、boss_configs、boss_keywords | 账户与独立采集规则 |
| ai_configs | 全局/账户模型地址、名称、API Key、批量大小、超时与协议 |
| scoring_rules、blacklists | 评分门槛及黑名单 |
| resumes、resume_profiles | 简历版本、本人补充及 AI 资料缓存 |
| jobs、job_snapshots | 平台职位标识、当前字段及历史快照 |
| tasks、events | 手动任务、步骤与统计事件 |
| ai_prompt_versions、ai_score_calls、score_audits | 提示词版本、AI 交互与逐职位审计 |
| matches | 匹配分数、依据、问候与有效期 |
| delivery_attempts | 首次联系状态、发送快照、去重占位与每日额度 |

固定配置使用独立列；JSON 文本用于可变分析和历史快照。AI Key 同存 `ai_configs.api_key`，普通接口、任务快照、评分审计和诊断不返回实际值；完整数据库备份包含密钥。旧版密钥表升级后保留，但运行时不再使用。

启用 WAL、FULL 同步和 10 秒锁等待。写事务使用 `BEGIN IMMEDIATE` 串行获取 SQLite 写锁，事务中只做数据库操作，浏览器和 AI 请求在事务外执行。唯一索引继续约束任务占位、职位去重和投递去重。关系及账户归属由 Rust 校验，不定义 SQL 外键或级联删除。

## 备份与恢复

桌面版在管理页“备份业务数据”生成一致性副本。Web 可在 SQLite 工具中用在线备份命令，或执行：

```sh
sqlite3 backend/data/jobs.sqlite3 ".backup '/绝对路径/jobs-backup.sqlite3'"
```

运行期间不能只复制主文件而忽略 WAL。恢复前完全停止使用该文件的服务，保留现有目录副本，再将备份放入新的数据目录并命名 `jobs.sqlite3`；不要混用旧 `-wal`、`-shm`。浏览器登录目录独立保存。备份含简历、投递及密钥，只供本人恢复；诊断分享使用脱敏导出。

仅重评见[清空评分说明](reset-scores.md)，重新导入简历/职位见[重新导入说明](reset-resume-and-jobs.md)。可选维护 SQL 仅列在对应文档中，须先停止任务和服务、备份后由本人执行；均保留投递账本和配置，不作为首次运行或升级步骤。
