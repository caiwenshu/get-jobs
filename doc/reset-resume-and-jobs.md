# 清空简历与职位，重新开始

这不是[统一流程](workflow.md)的常规步骤。补招聘者、调70/50门槛、升级投递账本均无需清库；可编辑精简资料仍为规划，以下 SQL 只针对已有17表。

以下为本人按需执行的维护 SQL；首发版不再分发独立重置脚本。这些维护语句仅由本人手动执行，服务启动和页面刷新不会执行。适用于当前17张业务表的数据库，不是新建库文件，不删除表或配置。delivery_attempts投递账本也保留：旧内部职位/任务/简历ID作为历史引用，其职位快照、平台职位ID、首次联系去重和每日额度不受清理影响，避免重新导入后重复发送。

## 清理范围

| 数据 | 处理 |
|---|---|
| 简历全部版本、结构化简历资料缓存 | 删除，下一次重新导入并提取 |
| 职位、职位快照、评分及问候草稿 | 删除，下次重新采集与评分 |
| AI交互、评分审计及人工核查标记 | 删除 |
| 任务、任务事件、由它们计算的统计 | 删除并归零 |
| 账户、Boss配置和关键词、AI配置、评分规则 | 保留 |
| 黑名单、提示词版本 | 保留 |
| 浏览器登录目录、服务端.env | 本SQL不访问或修改文件 |

对应删除9张表：score_audits、ai_score_calls、matches、events、tasks、resume_profiles、resumes、job_snapshots、jobs。保留其余8张业务表（7张配置表和投递账本），所有账户配置及全局配置均保留。管理端“清空当前账户采集数据”仍保留简历；这份手动SQL用于同时清掉简历、重新导入的场景。

## 操作步骤

1. 停止全部采集、评分和投递任务并等待结束，再停止后端，确保清理期间没有任务写入。
2. 先备份目标SQLite文件，在SQLite工具打开原数据库文件并粘贴下方完整 SQL；不要重新建库。
3. 核对脚本中的作用域：默认`INSERT INTO reset_scope VALUES (NULL);`表示清理全部账户。只清理一个账户时，将NULL改成带引号的账户UUID，例如`INSERT INTO reset_scope VALUES ('你的账户UUID');`；可从管理端账户接口或accounts表确认UUID。
4. 执行下方完整 SQL。脚本显示当前库、清理作用域及前后数量，用同一连接的DELETE事务按关联顺序清理；不重置自增序号，不关闭外键检查。
5. 重新启动后端、刷新管理端。先导入简历并核对教育经历与正文，再采集少量职位确认字段及匹配规则，随后开启批量评分。原账户和登录目录保留，登录失效时再通过管理端本人扫码。

清理后没有可复用的旧简历资料和评分，因此重新提取与评分会产生新的AI请求。评分审计用“未核查/已核查”记录核对进度；调整判分标准使用提示词版本或评分规则，不再填写人工分数或意见。

## 手动维护 SQL

停止任务、备份并关闭服务后执行。以下是清理数据的可选操作，与首次运行建库无关。

```sql
-- 重新导入简历、重新采集职位时使用；适用于当前17张业务表的SQLite库。
-- 执行前：先停止所有任务，再停止后端；在数据库工具中选择原业务库后执行整个文件。
-- 默认清理全部账户的简历与采集/评分数据；只清理一个账户时，将下面NULL改成带引号的账户UUID。
-- 保留：账户、Boss配置、关键词、AI配置、评分规则、黑名单、提示词版本、delivery_attempts投递账本。
-- 投递账本保留职位快照、首次联系去重及每日额度，不能通过清理简历/职位来重置重复投递保护。
-- 浏览器登录目录和服务端.env不在数据库中，本SQL不修改这些文件。
-- 删除范围：全部简历版本、简历资料缓存、职位、职位快照、评分/问候草稿、评分审计/核查标记、AI交互、任务和事件统计。
-- 使用DELETE事务，不删除表、不重建数据库、不添加外键，也不重置自增序号。

DROP TABLE IF EXISTS temp.reset_scope;
CREATE TEMP TABLE reset_scope(account_id TEXT);
INSERT INTO reset_scope VALUES (NULL);

SELECT 'SQLite' AS `当前业务库`, COALESCE((SELECT account_id FROM reset_scope), '全部账户') AS `本次清理范围`;
SELECT '简历版本' AS `记录`, COUNT(*) AS `清理前数量` FROM `resumes` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '职位', COUNT(*) FROM `jobs` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '评分', COUNT(*) FROM `matches` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '任务', COUNT(*) FROM `tasks` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);

BEGIN IMMEDIATE;

-- 先删除评分和交互，再删除它们引用的任务、简历和职位。
DELETE FROM `score_audits` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
DELETE FROM `ai_score_calls` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
DELETE FROM `matches` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
DELETE FROM `events` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
DELETE FROM `tasks` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
DELETE FROM `resume_profiles` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
DELETE FROM `resumes` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
-- 职位快照没有account_id，须在删除职位之前按职位所属账户定位。
DELETE FROM `job_snapshots` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `job_id` IN (SELECT `id` FROM `jobs` WHERE `account_id` = (SELECT account_id FROM reset_scope));
DELETE FROM `jobs` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);

COMMIT;

SELECT '简历版本' AS `记录`, COUNT(*) AS `清理后数量` FROM `resumes` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '职位', COUNT(*) FROM `jobs` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '评分', COUNT(*) FROM `matches` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '任务', COUNT(*) FROM `tasks` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);

DROP TABLE temp.reset_scope;
```
