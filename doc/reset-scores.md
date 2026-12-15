# 仅清空评分，重新评分

使用前先按[统一流程](workflow.md#哪些操作需要重新评分)判断是否必要。新增投递表、调门槛到70/50、修改薪资/黑名单/额度、仅补招聘者都不要求删除有效评分；缺招聘者应补采，重评不能修复该字段。

以下 SQL 仅供本人按需维护，不由服务自动运行；首发版 SQL 目录只保留完整空库定义。

1. 在管理端停止全部任务，包括投递，等待结束后停止后端。
2. 先备份目标SQLite文件，在SQLite工具打开原数据库文件并粘贴下方完整 SQL。默认`INSERT INTO reset_scope VALUES (NULL);`清理全部账户；仅清理一个账户时，将NULL改成该账户带引号的UUID，可在accounts表确认。
3. 用同一连接执行完整 SQL，核对作用域和清理前后数量。
4. 启动后端、刷新页面，手动开启“简历匹配评分”。无需重新采集职位或导入简历，有效简历画像继续复用；岗位评分会重新请求AI并产生用量。

删除matches、score_audits、ai_score_calls中的目标账户记录，以及kind=score的任务和对应事件，包括任务级资料准备、筛选和错误事件。独立的scored和score_前缀旧事件也删除，避免旧失败记录重新出现在评分审计中。评分统计随之清空，采集和投递统计保留。

保留职位/快照、所有简历版本和简历画像、账户/平台/AI/评分规则配置、黑名单、提示词版本以及采集和投递任务。投递账本不清理：历史评分ID继续作为历史引用，账本中的职位、策略和问候快照仍保留，不重置首次联系去重或每日额度。

维护 SQL 使用临时作用域表与 DELETE 事务，不修改业务表结构，不重置自增序号。不需要导入建库 SQL；同时删除简历和职位见[重新导入说明](reset-resume-and-jobs.md)。

## 手动维护 SQL

停止任务、备份并关闭服务后执行。以下是清理数据的可选操作，与首次运行建库无关。

```sql
-- 仅清空评分，保留已采集职位和简历，供本人手动重新开启评分。
-- 适用于当前业务库，须已包含 matches、score_audits、ai_score_calls、tasks、events。
-- 执行前：在管理端停止所有任务（包括投递），等待结束，再停止后端，避免并发读写评分。
-- 默认清空全部账户的评分。只清空一个账户时，将下面 NULL 改成带引号的账户 UUID。
-- 删除：匹配分数、技能覆盖明细、问候草稿、评分审计/人工核查标记、评分AI交互、评分任务及其事件。
-- 保留：账户及全部配置、提示词版本、黑名单、职位及快照、全部简历及简历画像缓存、采集/投递任务。
-- delivery_attempts 投递账本完整保留：历史评分ID作为历史引用，不清除去重保护或重置每日投递额度。
-- 采用 DELETE 事务，不删除表、不重建库、不定义外键、不重置自增序号。

DROP TABLE IF EXISTS temp.reset_scope;
CREATE TEMP TABLE reset_scope(account_id TEXT);
INSERT INTO reset_scope VALUES (NULL);

SELECT 'SQLite' AS `当前业务库`, COALESCE((SELECT account_id FROM reset_scope), '全部账户') AS `本次清理范围`;

SELECT '评分结果' AS `记录`, COUNT(*) AS `清理前数量` FROM `matches` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '评分审计', COUNT(*) FROM `score_audits` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '评分AI交互', COUNT(*) FROM `ai_score_calls` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '评分任务', COUNT(*) FROM `tasks` WHERE `kind` = 'score' AND ((SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope));

BEGIN IMMEDIATE;

-- 先清除派生记录，避免页面继续展示旧分数或旧审计。
DELETE FROM `score_audits` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
DELETE FROM `ai_score_calls` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);
DELETE FROM `matches` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope);

-- 删除评分任务的全部事件，包括简历资料准备、月薪/黑名单过滤、失败及用量事件。
-- 同时清掉旧版独立评分事件，防止任务缺失的 score_failed 又被审计页作为历史记录列出。
-- 采集和投递自己的事件保留；只属于评分的事件统计随之清空。
DELETE FROM `events`
WHERE ((SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope))
  AND (
    `task_id` IN (SELECT `id` FROM `tasks` WHERE `kind` = 'score')
    OR `kind` = 'scored'
    OR SUBSTR(`kind`,1,6) = 'score_'
  );

-- 必须在事件删除后清除评分任务，其他类型任务不删除。
DELETE FROM `tasks`
WHERE `kind` = 'score'
  AND ((SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope));

COMMIT;

SELECT '评分结果' AS `记录`, COUNT(*) AS `清理后数量` FROM `matches` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '评分审计', COUNT(*) FROM `score_audits` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '评分AI交互', COUNT(*) FROM `ai_score_calls` WHERE (SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope)
UNION ALL SELECT '评分任务', COUNT(*) FROM `tasks` WHERE `kind` = 'score' AND ((SELECT account_id FROM reset_scope) IS NULL OR `account_id` = (SELECT account_id FROM reset_scope));

-- 执行后重新启动后端、刷新管理端，再手动开启“简历匹配评分”。
-- 职位和简历仍在，无需重采/重传；有效简历画像仍复用，岗位评分将重新请求AI并产生用量。

DROP TABLE temp.reset_scope;
```
