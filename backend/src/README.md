# 后端源码约定

开发者私人数据复制位于developer_transfer.rs，由非默认developer-transfer特性及同名CLI启用；仅以MySQL只读快照复制到独立SQLite，并校验17表内容和事件序列。桌面默认不启用该模块，不在启动或安装中载入私人记录。详见[私人历史保留](../../doc/developer-data.md)。

diagnostics.rs独立记录白名单运行元数据，由桌面宿主注册tracing层及原生保存回调；desktop.rs导出接口只返回保存回执，不读取业务正文或原始日志。Web构造AppState时不启用诊断写入。边界和验证见[桌面诊断](../../doc/desktop-diagnostics.md)。

Web和桌面统一SQLite，db/backend.rs只保留SQLite连接、BEGIN IMMEDIATE写事务及缺表识别，不再有SQL方言分支。desktop特性仅增加本机管理与备份接口，Tauri宿主位于同级desktop/。两种运行方式共用初始化与升级，详见[数据库](../../doc/database.md)。

业务范围与当前差距见[统一流程](../../doc/workflow.md)。本次招聘者提取与投递排除原因沿用现有浏览器/Service边界；独立AI整理任务和可编辑精简资料版本仍为[规划](../../doc/resume-profile-editor.md)，尚未新增模块、表或启动迁移。

参照同工作区`iot-saas/iot-server`的API、Service、DB分层，以普通Rust模块和函数实现。后端独立编译运行，不依赖相邻仓库的私有crate。

```text
src/
├── api/                  路由、HTTP参数、页面令牌与响应包装
├── ai/
│   ├── client.rs         模型协议与用量解析
│   ├── transport.rs      HTTP、超时、响应捕获和脱敏
│   ├── text.rs           原文句段与编号
│   ├── resume_profile.rs 简历提取、证据/关键词校验与缓存
│   ├── evidence.rs       编号原文协议与回填
│   ├── engine.rs         五维计分、年限合并及硬条件
│   ├── core_skills.rs    核心技能证据校验、覆盖率计算与门槛快照
│   ├── resume_supplement.rs 本人技术/实践规范化、独立证据与精确技术匹配
│   ├── batching.rs       明细批量上限与明确截断后的有限拆分
│   ├── applicability.rs  可选维度校正与已提供引文校验，保留审计标记
│   ├── consistency.rs    无简历证据的正向项计0、保留权重/分母与行业标记冲突
│   ├── experience.rs     无量化年限时的字段一致性校正与审计标记
│   ├── education.rs      学历/专业独立门槛与得分上限
│   ├── prompts.rs        账户提示词版本与默认文件
│   ├── matching.rs       批次交互和原始快照
│   ├── runner.rs         筛选、评分缓存和逐职位执行
│   ├── audit.rs          审计查询、人工核查标记与收尾事务
│   └── types.rs          评分审计领域数据结构
├── service/
│   ├── management.rs     账户、简历、配置和管理端查询
│   ├── configuration.rs  配置组装、继承与保存事务
│   ├── persistence.rs    职位/快照/事件及评分写入事务
│   ├── relations.rs      关联存在性与账户归属校验
│   ├── tasks.rs          手动开启、停止、任务快照和生命周期
│   ├── matching_policy.rs 页面与首次投递共用有效性/硬门槛
│   ├── delivery.rs       候选冻结、额度、去重、复核与人工核验
│   ├── boss_delivery.rs  独立分阶段首次问候发送器，DOM脚本在同名js
│   ├── browser.rs        Boss只读浏览器会话与采集流程
│   ├── boss_salary.rs    已加载页面薪资档位解析、交集映射与搜索顺序
│   ├── chrome_cdp.rs     Rust按需启动账户Chrome、进程/端口归属和恢复
│   ├── cdp_transport.rs  原生CDP连接及目标页面会话范围
│   ├── webdriver.rs      管理端操作触发的驱动按需启动、复用与回收
│   └── filtering.rs      黑名单判断
├── db/                   按业务划分Repository
├── common/               集中配置、统一错误、请求日志
├── model.rs              配置、领域输入及数据库实体
├── delivery_types.rs     投递候选和账本类型
├── lib.rs                共享AppState与模块组装
└── main.rs               配置、连接池、HTTP与退出信号
```

- API只提取参数并调用Service，不编写SQL或直接调用Repository。
- Service负责输入校验、业务判断和事务；不依赖Axum类型，不编写SQL。
- AI模块遵守同一边界：client/transport/engine不依赖HTTP路由，AI业务事务集中在matching/audit等，SQL仍集中在db/ai_audit.rs。service/mod.rs仅保留旧AI路径兼容导出。
- DB只负责参数化SQL及具名结果映射，不依赖API或Service，不创建/提交业务事务。
- Repository构造仅克隆同一SQLx连接池句柄，不新建连接池或执行SQL。事务内方法接收Service提供的连接。
- SQLite不定义外键。Service在写事务内校验账户及关联归属；相关写入一起提交或回滚。
- `Settings::from_env()`集中读取运行环境，现有系统变量优先。AI密钥与连接参数同存ai_configs，ai_keys.rs按配置行ID在实际调用时读取，不读取密钥环境变量。
- Web与桌面共用SQLite空库初始化和事务版本升级；未知或不完整库拒绝覆盖，不修改历史任务状态。
- Ctrl+C/SIGTERM通知当前进程任务取消并等待收尾，不清理上一次异常退出遗留的数据库记录。
- 单元测试存放在`tests/unit/`，以`#[cfg(test)]`及`#[path]`引用；临时SQLite和模拟平台集成测试保留在`tests/`根目录并默认运行；旧MySQL专属升级测试归档，完整历史导入测试须显式启用。

具体对照及当前功能验收边界见[后端模板检查](../../doc/backend-template.md)。
评分代码、提示词及审计流程见[独立AI评分](../../doc/ai-scoring.md)。
首次问候、账本与人工接手规则见[投递执行](../../doc/delivery-plan.md)；采集模块不调用发送器，投递模块不调用AI或补采集。
