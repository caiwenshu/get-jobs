-- 完整SQLite空库表定义，Web与桌面首次启动共用；无需逐个执行升级SQL。
-- 仅用于新空库；应用在事务中执行，已有库由Rust校验并保留记录。
-- 表关系由Rust校验，不定义外键；JSON仅用于快照、证据与审计。

-- accounts
CREATE TABLE `accounts` (
  -- 账户UUID，数据与浏览器目录隔离标识
  `id` TEXT NOT NULL,
  -- 用户设置的账户显示名称
  `name` TEXT NOT NULL,
  -- 账户创建UTC时间
  `created_at` TEXT NOT NULL,
  PRIMARY KEY (`id`)
);


-- boss_configs
CREATE TABLE `boss_configs` (
  -- 所属Boss账户UUID，一账户一份配置
  `account_id` TEXT NOT NULL,
  -- Boss城市代码，例如101020100
  `city_code` TEXT NOT NULL,
  -- 期望税前月薪最低边界，人民币元；NULL不限，岗位最高值须不低于此值
  `salary_min_yuan` INTEGER DEFAULT NULL CHECK (`salary_min_yuan` >= 0),
  -- 期望税前月薪最高边界，人民币元；NULL不限，岗位最低值须不高于此值
  `salary_max_yuan` INTEGER DEFAULT NULL CHECK (`salary_max_yuan` >= 0),
  -- 单轮采集或首次投递职位上限，1至500
  `max_jobs` INTEGER NOT NULL CHECK (`max_jobs` >= 0),
  -- 每关键词最多滚动次数，1至30
  `max_scrolls` INTEGER NOT NULL CHECK (`max_scrolls` >= 0),
  -- 平台访问最小间隔秒数，至少5秒
  `delay_min_seconds` INTEGER NOT NULL CHECK (`delay_min_seconds` >= 0),
  -- 平台访问最大间隔秒数，最多120秒
  `delay_max_seconds` INTEGER NOT NULL CHECK (`delay_max_seconds` >= 0),
  -- 单轮采集或投递最长运行分钟数，1至120
  `max_run_minutes` INTEGER NOT NULL CHECK (`max_run_minutes` >= 0),
  -- 北京时间每日首次投递上限，预占及待核验也占额度
  `daily_delivery_limit` INTEGER NOT NULL CHECK (`daily_delivery_limit` >= 0),
  PRIMARY KEY (`account_id`),
  CONSTRAINT `boss_budget` CHECK (((`max_jobs` between 1 and 500) and (`max_scrolls` between 1 and 30) and (`max_run_minutes` between 1 and 120))),
  CONSTRAINT `boss_delay` CHECK (((`delay_min_seconds` >= 5) and (`delay_max_seconds` >= `delay_min_seconds`) and (`delay_max_seconds` <= 120))),
  CONSTRAINT `boss_delivery_limit` CHECK ((`daily_delivery_limit` between 1 and 1000)),
  CONSTRAINT `boss_salary_range` CHECK ((`salary_min_yuan` IS NULL OR `salary_min_yuan` BETWEEN 1 AND 1000000) AND (`salary_max_yuan` IS NULL OR `salary_max_yuan` BETWEEN 1 AND 1000000) AND (`salary_min_yuan` IS NULL OR `salary_max_yuan` IS NULL OR `salary_min_yuan` <= `salary_max_yuan`))
);


-- boss_keywords
CREATE TABLE `boss_keywords` (
  -- 所属Boss账户UUID
  `account_id` TEXT NOT NULL,
  -- 关键词执行顺序，从0开始
  `position` INTEGER NOT NULL CHECK (`position` >= 0),
  -- 职位搜索关键词
  `keyword` TEXT NOT NULL,
  PRIMARY KEY (`account_id`,`position`)
);


-- ai_configs
CREATE TABLE `ai_configs` (
  -- AI配置UUID
  `id` TEXT NOT NULL,
  -- NULL为全局默认；账户UUID表示该账户完整覆盖配置
  `account_id` TEXT DEFAULT NULL,
  -- 自动生成作用域，用于约束全局及每账户至多一份配置
  `scope_key` TEXT GENERATED ALWAYS AS (coalesce(`account_id`,'global')) STORED,
  -- 兼容Chat Completions的基础地址，包含v1路径
  `base_url` TEXT NOT NULL,
  -- 模型名称
  `model` TEXT NOT NULL,
  -- 历史密钥标识，仅供旧数据迁移兼容
  `api_key_env` TEXT NOT NULL,
  -- 实际AI密钥，与连接配置同一行保存；API不回显，留空更新保留原值
  `api_key` TEXT DEFAULT NULL,
  -- 每批匹配职位数，1至10
  `batch_size` INTEGER NOT NULL CHECK (`batch_size` >= 0),
  -- 模型请求超时秒数，10至300
  `timeout_seconds` INTEGER NOT NULL CHECK (`timeout_seconds` >= 0),
  -- 结构化匹配协议版本，例如evidence-v1
  `prompt_version` TEXT NOT NULL,
  PRIMARY KEY (`id`),
  CONSTRAINT `ai_scope` UNIQUE (`scope_key`),
  CONSTRAINT `ai_batch` CHECK (((`batch_size` between 1 and 10) and (`timeout_seconds` between 10 and 300)))
);
CREATE INDEX `ai_configs_account_id` ON `ai_configs` (`account_id`);

-- scoring_rules
CREATE TABLE `scoring_rules` (
  -- 评分规则UUID
  `id` TEXT NOT NULL,
  -- NULL为全局默认；账户UUID表示独立覆盖规则
  `account_id` TEXT DEFAULT NULL,
  -- 自动生成作用域，全局及每账户各至多一份规则
  `scope_key` TEXT GENERATED ALWAYS AS (coalesce(`account_id`,'global')) STORED,
  -- 技能权重，默认40
  `skills_weight` INTEGER NOT NULL CHECK (`skills_weight` >= 0),
  -- 职责与项目权重，默认25
  `responsibilities_weight` INTEGER NOT NULL CHECK (`responsibilities_weight` >= 0),
  -- 相关年限权重，默认20
  `experience_weight` INTEGER NOT NULL CHECK (`experience_weight` >= 0),
  -- 行业背景权重，默认10
  `industry_weight` INTEGER NOT NULL CHECK (`industry_weight` >= 0),
  -- 学历资格权重，默认5
  `education_weight` INTEGER NOT NULL CHECK (`education_weight` >= 0),
  -- 高匹配总分门槛，0至100，默认80
  `threshold` REAL NOT NULL,
  -- 核心技能最低覆盖百分比，默认70
  `minimum_core_coverage` INTEGER NOT NULL CHECK (`minimum_core_coverage` >= 0),
  -- 评分有效自然月数，默认12
  `validity_months` INTEGER NOT NULL CHECK (`validity_months` >= 0),
  -- 再次首次投递间隔自然月数，默认12，需重评且不自动追聊已有招聘者
  `redelivery_months` INTEGER NOT NULL CHECK (`redelivery_months` >= 0),
  PRIMARY KEY (`id`),
  CONSTRAINT `rules_scope` UNIQUE (`scope_key`),
  CONSTRAINT `rules_months` CHECK (((`validity_months` between 1 and 120) and (`redelivery_months` between 1 and 120))),
  CONSTRAINT `rules_threshold` CHECK (((`threshold` between 0 and 100) and (`minimum_core_coverage` <= 100))),
  CONSTRAINT `rules_weights` CHECK (((`skills_weight` > 0) and (`responsibilities_weight` > 0) and (((((`skills_weight` + `responsibilities_weight`) + `experience_weight`) + `industry_weight`) + `education_weight`) = 100)))
);
CREATE INDEX `scoring_rules_account_id` ON `scoring_rules` (`account_id`);

-- resumes
CREATE TABLE `resumes` (
  -- 简历版本UUID
  `id` TEXT NOT NULL,
  -- 所属账户UUID
  `account_id` TEXT NOT NULL,
  -- 简历名称
  `title` TEXT NOT NULL,
  -- 经用户检查的完整简历文字
  `content` TEXT NOT NULL,
  -- 本人确认熟悉的技术，规范化后每行一项，随简历版本保存
  `technical_skills` TEXT NOT NULL DEFAULT '',
  -- 本人补充的技术实践，每行一项，来源与PDF正文区分
  `skill_practices` TEXT NOT NULL DEFAULT '',
  -- 正文与技术补充的版本指纹，空补充兼容原文字SHA256
  `content_hash` TEXT NOT NULL,
  -- 版本创建UTC时间，最新版本启用
  `created_at` TEXT NOT NULL,
  PRIMARY KEY (`id`)
);
CREATE INDEX `resumes_resume_account` ON `resumes` (`account_id`,`created_at`);

-- resume_profiles
CREATE TABLE `resume_profiles` (
  -- 结构化简历资料UUID
  `id` TEXT NOT NULL,
  -- 所属账户UUID，账户隔离由代码校验
  `account_id` TEXT NOT NULL,
  -- 来源简历版本UUID，关联关系由代码校验
  `resume_id` TEXT NOT NULL,
  -- 来源简历文字SHA256指纹
  `resume_hash` TEXT NOT NULL,
  -- 提取协议、提示词、模型地址及名称指纹，不含密钥
  `extractor_hash` TEXT NOT NULL,
  -- 经原文核验的事实类型、关键词与证据，不是人工JSON配置
  `data` TEXT NOT NULL CHECK (`data` IS NULL OR json_valid(`data`)),
  -- 完整简历字符数，不等同Token数
  `source_chars` INTEGER NOT NULL CHECK (`source_chars` >= 0),
  -- 去重证据后匹配请求中资料字符数，不等同Token数
  `profile_chars` INTEGER NOT NULL CHECK (`profile_chars` >= 0),
  -- 首次提取响应报告的输入Token数；NULL表示未报告
  `input_tokens` INTEGER DEFAULT NULL CHECK (`input_tokens` >= 0),
  -- 首次提取响应报告的输出Token数；NULL表示未报告
  `output_tokens` INTEGER DEFAULT NULL CHECK (`output_tokens` >= 0),
  -- 成功提取并校验的UTC时间
  `created_at` TEXT NOT NULL,
  PRIMARY KEY (`id`),
  CONSTRAINT `profile_cache` UNIQUE (`account_id`,`resume_id`,`resume_hash`,`extractor_hash`)
);


-- blacklists
CREATE TABLE `blacklists` (
  -- 黑名单规则UUID
  `id` TEXT NOT NULL,
  -- 所属账户UUID
  `account_id` TEXT NOT NULL,
  -- company公司、job职位名、recruiter招聘者名、job_id职位标识
  `kind` TEXT NOT NULL,
  -- 匹配内容；前三类包含匹配，job_id精确匹配
  `value` TEXT COLLATE NOCASE NOT NULL,
  -- 添加原因或备注
  `reason` TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (`id`),
  CONSTRAINT `blacklist_identity` UNIQUE (`account_id`,`kind`,`value`)
);


-- jobs
CREATE TABLE `jobs` (
  -- 内部职位UUID
  `id` TEXT NOT NULL,
  -- 所属采集账户UUID
  `account_id` TEXT NOT NULL,
  -- Boss详情链接中的职位标识，大小写敏感
  `platform_job_id` TEXT NOT NULL,
  -- 平台招聘者标识，无法可靠读取时为空
  `recruiter_id` TEXT NOT NULL DEFAULT '',
  -- 职位名称
  `title` TEXT NOT NULL,
  -- 公司名称
  `company` TEXT NOT NULL DEFAULT '',
  -- 招聘者显示名称
  `recruiter` TEXT NOT NULL DEFAULT '',
  -- 平台原始薪资文本，不混用年薪与月薪单位
  `salary` TEXT NOT NULL DEFAULT '',
  -- 职位城市或工作地点文本
  `location` TEXT NOT NULL DEFAULT '',
  -- 经过域名及标识校验的Boss详情链接
  `url` TEXT NOT NULL,
  -- 完整职位描述JD，评分输入依据
  `description` TEXT NOT NULL,
  -- 标题公司薪资地点和JD的SHA256指纹
  `content_hash` TEXT NOT NULL,
  -- active可评分、closed明确关闭；黑名单独立判断
  `status` TEXT NOT NULL,
  -- 首次成功落库UTC时间，更新不覆盖
  `first_seen_at` TEXT NOT NULL,
  -- 最近成功读取UTC时间
  `last_seen_at` TEXT NOT NULL,
  PRIMARY KEY (`id`),
  CONSTRAINT `job_identity` UNIQUE (`account_id`,`platform_job_id`)
);


-- job_snapshots
CREATE TABLE `job_snapshots` (
  -- 快照UUID
  `id` TEXT NOT NULL,
  -- 内部职位UUID
  `job_id` TEXT NOT NULL,
  -- 快照内容SHA256指纹
  `content_hash` TEXT NOT NULL,
  -- 采集当时完整结构化职位快照，用于历史审阅而非检索主表
  `payload` TEXT NOT NULL CHECK (`payload` IS NULL OR json_valid(`payload`)),
  -- 快照创建UTC时间
  `created_at` TEXT NOT NULL,
  PRIMARY KEY (`id`),
  CONSTRAINT `snapshot_identity` UNIQUE (`job_id`,`content_hash`)
);


-- tasks
CREATE TABLE `tasks` (
  -- 任务UUID
  `id` TEXT NOT NULL,
  -- 执行账户UUID
  `account_id` TEXT NOT NULL,
  -- collect采集、score评分、deliver首次投递
  `kind` TEXT NOT NULL,
  -- running、waiting_verification等待人工验证、completed、failed、cancelled、interrupted
  `state` TEXT NOT NULL,
  -- 运行或等待验证时为账户UUID，结束置NULL，唯一索引防止并发启动
  `active_key` TEXT DEFAULT NULL,
  -- 运行参数快照及分阶段进度；任务kind/state等查询字段独立存储
  `details` TEXT NOT NULL CHECK (`details` IS NULL OR json_valid(`details`)),
  -- 启动UTC时间
  `created_at` TEXT NOT NULL,
  -- 最近进度或状态更新UTC时间
  `updated_at` TEXT NOT NULL,
  PRIMARY KEY (`id`),
  CONSTRAINT `active_key` UNIQUE (`active_key`)
);
CREATE INDEX `tasks_account_id` ON `tasks` (`account_id`);

-- events
CREATE TABLE `events` (
  -- 自增事件ID
  `id` INTEGER PRIMARY KEY AUTOINCREMENT,
  -- 所属任务UUID
  `task_id` TEXT NOT NULL,
  -- 所属账户UUID
  `account_id` TEXT NOT NULL,
  -- 内部职位UUID；未识别到职位时为空
  `job_id` TEXT DEFAULT NULL,
  -- viewed、scored、score_reused、blacklisted及各类失败事件
  `kind` TEXT NOT NULL,
  -- 随事件类型变化的补充信息，例如错误原因和分数
  `detail` TEXT NOT NULL CHECK (`detail` IS NULL OR json_valid(`detail`)),
  -- 事件UTC时间，按北京时间日边界统计
  `created_at` TEXT NOT NULL
);
CREATE INDEX `events_task_id` ON `events` (`task_id`);
CREATE INDEX `events_event_daily` ON `events` (`account_id`,`created_at`,`kind`);

-- ai_prompt_versions
CREATE TABLE `ai_prompt_versions` (
  -- 不可变提示词版本UUID
  `id` TEXT NOT NULL,
  -- 所属账户UUID，由代码校验归属
  `account_id` TEXT NOT NULL,
  -- 版本名称
  `title` TEXT NOT NULL,
  -- 评分规则提示词正文，不包含密钥
  `content` TEXT NOT NULL,
  -- 正文SHA256，参与评分缓存身份
  `content_hash` TEXT NOT NULL,
  -- 启用时为账户UUID，每账户至多一个启用版本
  `active_key` TEXT DEFAULT NULL,
  -- 版本创建UTC时间
  `created_at` TEXT NOT NULL,
  PRIMARY KEY (`id`),
  CONSTRAINT `prompt_active` UNIQUE (`active_key`)
);
CREATE INDEX `ai_prompt_versions_prompt_account` ON `ai_prompt_versions` (`account_id`,`created_at`);

-- ai_score_calls
CREATE TABLE `ai_score_calls` (
  -- AI调用UUID，与日志调用编号相同
  `id` TEXT NOT NULL,
  -- 所属账户UUID
  `account_id` TEXT NOT NULL,
  -- 所属评分任务UUID
  `task_id` TEXT NOT NULL,
  -- 任务内批次序号，从1开始
  `batch_no` INTEGER NOT NULL CHECK (`batch_no` >= 0),
  -- 实际使用的简历版本UUID
  `resume_id` TEXT NOT NULL,
  -- 实际使用的结构化简历UUID
  `profile_id` TEXT NOT NULL,
  -- 页面提示词版本UUID，内置或文件版本为空
  `prompt_id` TEXT DEFAULT NULL,
  -- 本次固定提示词正文SHA256
  `prompt_hash` TEXT NOT NULL,
  -- 本次提示词版本名称快照
  `prompt_name` TEXT NOT NULL,
  -- 本次规则提示词原文，文件以后变化不覆盖历史
  `prompt_content` TEXT NOT NULL,
  -- 模型名称快照
  `model` TEXT NOT NULL,
  -- 实际Chat Completions地址，不含认证头
  `endpoint` TEXT NOT NULL,
  -- 本次请求超时秒数
  `timeout_seconds` INTEGER NOT NULL CHECK (`timeout_seconds` >= 0),
  -- running、succeeded、failed或cancelled
  `state` TEXT NOT NULL,
  -- 实际发送的请求JSON，密钥脱敏
  `request_json` TEXT NOT NULL CHECK (`request_json` IS NULL OR json_valid(`request_json`)),
  -- 实际收到的完整JSON响应，剔除思考和密钥字段
  `response_json` TEXT DEFAULT NULL CHECK (`response_json` IS NULL OR json_valid(`response_json`)),
  -- 本次确定性计分规则快照
  `rules_json` TEXT NOT NULL CHECK (`rules_json` IS NULL OR json_valid(`rules_json`)),
  -- 失败代码，成功时为空
  `error_code` TEXT DEFAULT NULL,
  -- 安全错误摘要，不虚构未收到的返回
  `error_message` TEXT,
  -- 服务商回报输入Token，缺失为NULL
  `input_tokens` INTEGER DEFAULT NULL CHECK (`input_tokens` >= 0),
  -- 服务商回报输出Token，缺失为NULL
  `output_tokens` INTEGER DEFAULT NULL CHECK (`output_tokens` >= 0),
  -- 服务商回报缓存输入Token，缺失为NULL
  `cached_input_tokens` INTEGER DEFAULT NULL CHECK (`cached_input_tokens` >= 0),
  -- 完整调用耗时毫秒
  `elapsed_ms` INTEGER DEFAULT NULL CHECK (`elapsed_ms` >= 0),
  -- 开始UTC时间
  `created_at` TEXT NOT NULL,
  -- 最近更新UTC时间
  `updated_at` TEXT NOT NULL,
  PRIMARY KEY (`id`)
);
CREATE INDEX `ai_score_calls_call_account_time` ON `ai_score_calls` (`account_id`,`created_at`);
CREATE INDEX `ai_score_calls_call_task` ON `ai_score_calls` (`account_id`,`task_id`);

-- score_audits
CREATE TABLE `score_audits` (
  -- 逐职位评分审计UUID
  `id` TEXT NOT NULL,
  -- 所属账户UUID
  `account_id` TEXT NOT NULL,
  -- 评分、调用或历史事件的稳定来源标识
  `source_key` TEXT NOT NULL,
  -- 关联AI调用UUID，旧记录可能没有
  `call_id` TEXT DEFAULT NULL,
  -- 来源任务UUID，旧记录可能缺失
  `task_id` TEXT DEFAULT NULL,
  -- 来源职位UUID
  `job_id` TEXT NOT NULL,
  -- 实际简历版本UUID，旧失败记录可能缺失
  `resume_id` TEXT DEFAULT NULL,
  -- 成功评分UUID
  `match_id` TEXT DEFAULT NULL,
  -- 历史失败事件ID，用于去重与回溯
  `legacy_event_id` INTEGER DEFAULT NULL,
  -- running、success、failed或cancelled
  `outcome` TEXT NOT NULL,
  -- Rust校验后总分，失败时为空
  `score` REAL DEFAULT NULL,
  -- 失败代码
  `error_code` TEXT DEFAULT NULL,
  -- 逐职位失败原因
  `error_message` TEXT,
  -- 实际输入职位快照，避免当前JD替换历史输入
  `job_snapshot` TEXT NOT NULL CHECK (`job_snapshot` IS NULL OR json_valid(`job_snapshot`)),
  -- 已校验结果快照，失败时可能为空
  `result_json` TEXT DEFAULT NULL CHECK (`result_json` IS NULL OR json_valid(`result_json`)),
  -- 人工核查pending未核查、checked已核查；旧状态读取兼容
  `review_state` TEXT NOT NULL DEFAULT 'pending',
  -- 旧版兼容列，当前固定NULL，不参与人工核查或AI评分
  `expected_score` REAL DEFAULT NULL,
  -- 旧版兼容列，当前固定空文本，不读取或提交人工意见
  `review_note` TEXT NOT NULL,
  -- 人工核查UTC时间，未核查为NULL
  `reviewed_at` TEXT DEFAULT NULL,
  -- 评分尝试UTC时间
  `created_at` TEXT NOT NULL,
  -- 最近更新UTC时间
  `updated_at` TEXT NOT NULL,
  PRIMARY KEY (`id`),
  CONSTRAINT `audit_source` UNIQUE (`account_id`,`source_key`)
);
CREATE INDEX `score_audits_audit_account_time` ON `score_audits` (`account_id`,`created_at`);
CREATE INDEX `score_audits_audit_call` ON `score_audits` (`call_id`);
CREATE INDEX `score_audits_audit_match` ON `score_audits` (`match_id`);
CREATE INDEX `score_audits_audit_event` ON `score_audits` (`legacy_event_id`);

-- matches
CREATE TABLE `matches` (
  -- 匹配记录UUID
  `id` TEXT NOT NULL,
  -- 匹配所属账户UUID
  `account_id` TEXT NOT NULL,
  -- 内部职位UUID
  `job_id` TEXT NOT NULL,
  -- 参与评分的简历版本UUID
  `resume_id` TEXT NOT NULL,
  -- 评分时简历文字指纹
  `resume_hash` TEXT NOT NULL,
  -- 评分时职位内容指纹
  `job_hash` TEXT NOT NULL,
  -- 权重与算法版本指纹，不含投递阈值
  `rules_hash` TEXT NOT NULL,
  -- 模型地址名称及提示词指纹，不含密钥
  `ai_hash` TEXT NOT NULL,
  -- Rust计算的0至100匹配总分，保留一位小数
  `score` REAL NOT NULL,
  -- eligible_preview候选、below_threshold低分、review待确认、blocked不满足
  `recommendation` TEXT NOT NULL,
  -- 分项分数、原文依据、差距、硬条件及未发送问候草稿
  `result` TEXT NOT NULL CHECK (`result` IS NULL OR json_valid(`result`)),
  -- 成功评分UTC时间
  `evaluated_at` TEXT NOT NULL,
  -- 评分原始到期UTC时间，读取时还检查当前有效期
  `expires_at` TEXT NOT NULL,
  PRIMARY KEY (`id`)
);
CREATE INDEX `matches_resume_id` ON `matches` (`resume_id`);
CREATE INDEX `matches_match_cache` ON `matches` (`job_id`,`resume_id`,`evaluated_at`);
CREATE INDEX `matches_match_account` ON `matches` (`account_id`,`evaluated_at`);

-- delivery_attempts
CREATE TABLE `delivery_attempts` (
  -- 本次投递尝试UUID
  `id` TEXT NOT NULL,
  -- 所属Boss账户UUID，由代码校验
  `account_id` TEXT NOT NULL,
  -- 所属投递任务UUID，任务清理后仍保留此历史
  `task_id` TEXT NOT NULL,
  -- 当时内部职位UUID，重采可能变化
  `job_id` TEXT NOT NULL,
  -- Boss职位标识，跨重新采集保持去重，大小写敏感
  `platform_job_id` TEXT NOT NULL,
  -- 实际使用的评分记录UUID
  `match_id` TEXT NOT NULL,
  -- 实际使用的简历版本UUID
  `resume_id` TEXT NOT NULL,
  -- 账户和招聘者标识或公司姓名的SHA256会话去重键
  `recruiter_key` TEXT NOT NULL,
  -- 活动或已联系职位占位，唯一约束避免重复尝试
  `job_guard` TEXT DEFAULT NULL,
  -- 招聘者联系占位，同一招聘者不按不同职位重复开场
  `contact_guard` TEXT DEFAULT NULL,
  -- reserved预占、attempting已开始、sent已确认、unknown待核验、existing已有沟通、failed未发送
  `state` TEXT NOT NULL,
  -- 此次占用的北京时间自然日；实际发送前跨日会再校验并调整
  `quota_day` TEXT NOT NULL,
  -- 占用每日限额：预占、可能发送、已确认或待核验为true
  `quota_consumed` boolean NOT NULL,
  -- 从已评分结果冻结的本岗位首次问候，不在投递时调用AI
  `greeting` TEXT NOT NULL,
  -- 当时职位信息快照，用于历史展示而非配置
  `job_snapshot` TEXT NOT NULL CHECK (`job_snapshot` IS NULL OR json_valid(`job_snapshot`)),
  -- 当时简历哈希、规则和提示词身份与资格证据
  `policy_snapshot` TEXT NOT NULL CHECK (`policy_snapshot` IS NULL OR json_valid(`policy_snapshot`)),
  -- 平台成功回执、本人消息标识或人工核验来源，不保存Cookie
  `receipt_json` TEXT DEFAULT NULL CHECK (`receipt_json` IS NULL OR json_valid(`receipt_json`)),
  -- 未发送或待核验原因
  `reason` TEXT DEFAULT NULL,
  -- 预占UTC时间
  `created_at` TEXT NOT NULL,
  -- 首个可能建立联系动作的UTC时间
  `started_at` TEXT DEFAULT NULL,
  -- 确认发送UTC时间，不冒充HR反馈时间
  `sent_at` TEXT DEFAULT NULL,
  -- 最近状态更新UTC时间
  `updated_at` TEXT NOT NULL,
  PRIMARY KEY (`id`),
  CONSTRAINT `delivery_job_guard` UNIQUE (`job_guard`),
  CONSTRAINT `delivery_contact_guard` UNIQUE (`contact_guard`)
);
CREATE INDEX `delivery_attempts_delivery_quota` ON `delivery_attempts` (`account_id`,`quota_day`,`quota_consumed`);
CREATE INDEX `delivery_attempts_delivery_job_history` ON `delivery_attempts` (`account_id`,`platform_job_id`,`created_at`);
CREATE INDEX `delivery_attempts_delivery_task` ON `delivery_attempts` (`account_id`,`task_id`);

-- 与当前完整结构对应的版本；手动导入空库后也可直接由应用打开。
PRAGMA user_version = 3;
