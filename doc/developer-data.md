# 旧 MySQL 历史迁移到 SQLite

正常 Web 和桌面运行均只使用 SQLite。`developer-transfer` 是显式启用的一次性只读导入工具，默认构建和桌面包不启用 MySQL 驱动，也不会自动读取或同步旧 MySQL。

迁移保留 17 张关联业务表，包括账户、简历、职位快照、评分、审计、提示词、投递账本、sent/unknown 状态、去重保护、每日额度与事件自增序列。复制期间校验源库无活动任务、无进行中的投递占位，并复查源数据未变化。源库只读，不执行升级、清理、重评或发送。

## 一次性迁移

1. 停止使用旧库的任务和服务；保留旧 .env 的私人副本。不要覆盖仍在使用的数据库文件。
2. 从旧环境文件生成完整私人快照；文件路径应位于已忽略的 data 目录，不能提交或放入安装包。

```sh
cargo run --manifest-path backend/Cargo.toml --features developer-transfer --bin developer_transfer -- \
  export-full backend/data/legacy-mysql/source.env backend/data/legacy-mysql/history.sqlite3
cargo run --manifest-path backend/Cargo.toml --features developer-transfer --bin developer_transfer -- \
  verify backend/data/legacy-mysql/history.sqlite3
cargo run --manifest-path backend/Cargo.toml --features developer-transfer --bin developer_transfer -- \
  activate backend/data/legacy-mysql/history.sqlite3 backend/data
```

3. 删除 Web `.env` 的旧 MySQL `DATABASE_URL` 行以使用 `DATA_DIR/jobs.sqlite3`，或改为目标 `sqlite://...` 文件。然后按 README 正常 `cargo run`。
4. 核对职位、评分、投递成功/待核验数量及 AI 配置。迁移不替代当前平台登录；Web 原浏览器目录保留时可复用登录，跨机器仍需本人扫码。

`export-full`（清单版本2）包含数据库中已保存的实际 AI Key，优先读取 `ai_configs.api_key`，没有直接值时兼容旧密钥表并严格区分标识大小写；不从 AI_API_KEY 环境变量读取值。密钥只存在私人数据库内，清单只存校验摘要，命令不打印正文或密钥。

原 `export`（清单版本1）仍用于不含密钥的历史快照，兼容原有私人副本；此方式排除密钥列，启用后需要在页面保存密钥。`verify` 同时检查整文件哈希、逐表记录与内容、事件序列及 SQLite 完整性；完整迁移额外核验密钥摘要。

`activate` 可用于 Web 或桌面数据目录。目标不存在才安装；已有空库先备份；已有相同历史可重复核对，已有不同业务数据或完整迁移中的密钥不同则拒绝覆盖。版本1历史再次核对保留目标已保存密钥。旧主库及 WAL/SHM 一起保留，不混合文件。

Web 与桌面默认是两个 SQLite 文件，不存在持续同步。后续任务应选定一个入口；如需共用已有桌面库，可明确指定该文件，并保留原目录与备份。普通安装包仍只有程序和空表定义，不包含开发者记录、密钥、简历或浏览器登录资料。

首发版不再分发旧 MySQL 建库、升级与定向修复 SQL；导入工具直接只读旧库，不依赖这些文件。迁移测试使用隔离生成的虚构源库。日常 SQLite 备份与恢复见[数据库](database.md)。

导入连接临时设置information_schema_stats_expiry=0读取实时自增元数据，并在第二个只读快照复核序列。MySQL将AUTO_INCREMENT列视为动态统计元数据，说明见[官方变量文档](https://dev.mysql.com/doc/refman/8.4/en/server-system-variables.html#sysvar_information_schema_stats_expiry)。序列或内容变化会中止，不以猜测值继续迁移。
