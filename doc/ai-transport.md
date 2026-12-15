# AI响应与诊断

当前实际调用用于连接测试、简历事实提取和职位匹配；查看页面/候选不调用AI。按[统一流程](workflow.md)，首次问候与匹配同次生成，投递阶段不重新请求文案。独立AI整理精简资料的调用与任务审计仍待实现，见[规划](resume-profile-editor.md)。

传输与客户端现在位于`backend/src/ai/transport.rs`、`client.rs`；评分批次的脱敏实际交互还会保存到审计表，可在页面逐条核对。模块、提示词版本和已有库升级见[独立评分与审计](ai-scoring.md)。

## 分清失败层次

模型的JSON内容包在Chat Completions接口的外层JSON里。旧实现把整个HTTP正文读取与解析写成 `response.json().await`，用同一句“AI响应不是JSON”包装所有错误，无法区分正文读取中断、超时、HTML、空响应或无效JSON。

现在分层处理：

1. 请求与响应头：显式发送 `Accept: application/json`、`Accept-Encoding: identity`、`stream:false`，禁止自动重定向；非成功HTTP状态按401、403、429、5xx等给出安全提示，不回显服务商错误正文。当前未启用HTTP自动解压，因此明确协商非压缩响应；仍返回gzip等编码时单独报错，不把压缩字节当JSON解析。
2. 正文读取：按块读取，沿用账户的10～300秒请求超时，完整响应最多2MiB。连接超时、正文超时、正文中断和超限使用不同错误代码。
3. 外层JSON：接受正常JSON前的空白保活行及UTF-8 BOM。按实际正文解析，兼容返回JSON但Content-Type标错的接口；HTML、SSE、空白、非UTF-8与无效JSON分别描述，不从任意文本中拼凑JSON。
4. Chat协议：检查 `choices[0].message.content`，拒绝服务商错误对象和其他协议响应；不把reasoning_content当作答案。
5. 模型结果：区分空内容、输出截断、内容过滤和工具调用。简历提取阶段这些不合格结果仍最多纠正一次，并保留已回报用量；岗位匹配仍需完整JSON、职位标识和证据校验。

HTTP层失败不会自动重试，避免把网关/网络问题变成重复付费请求。旧失败响应未保留正文时，不能仅凭旧错误断言是哪个原因，也不应把它当成简历文字有误。

## 地址和DeepSeek适配

配置基础地址，由Rust追加 `/chat/completions`。例如OpenAI为 `https://api.openai.com/v1`，DeepSeek为 `https://api.deepseek.com`；不要把完整请求路径填入基础地址，也不能将Responses或Anthropic接口当Chat接口使用。

本次核对的 `deepseek-flash` 与DeepSeek根地址均为[官方支持的配置](https://api-docs.deepseek.com/)。官方文档说明[默认开启思考模式](https://api-docs.deepseek.com/guides/thinking_mode/)；本工具对官方DeepSeek地址下的简历提取、岗位评分和连接检查均明确设置 `thinking.type=disabled`，减少结构化任务的额外等待。提取和连接检查分别设置8192和128个输出Token上限，岗位评分不强制设置输出上限，避免大批次被截断；其他提供方不强制添加推理参数。该设置不能保证网络和服务商永不超时，也不据此断言历史超时唯一由思考模式造成。

[官方保活说明](https://api-docs.deepseek.com/quick_start/rate_limit/)规定非流式请求可能在最终JSON前返回空行，流式请求使用SSE注释；空行本身不会破坏JSON解析。[JSON模式说明](https://api-docs.deepseek.com/guides/json_mode/)提示模型内容可能只剩空白或因输出上限截断；这与HTTP正文不是JSON属于不同层次。

## 日志与错误代码

| 事件 | 摘要 |
|---|---|
| ai_request | 发送端点、模型、超时、非流式及是否显式关闭思考 |
| ai_request_json / ai_response_json | get_jobs::ai_io目标下的实际请求JSON及完整接口响应JSON，含最终模型content，脱敏并剔除思考字段 |
| ai_http_response | 实际请求端点、HTTP状态、白名单Content-Type/Content-Encoding分类、响应头耗时 |
| ai_http_body | 正文总字节数、json_like/html/sse/empty等分类、解析结果、总耗时 |
| ai_http_failed | 请求或读取阶段、错误代码、已读取字节、耗时 |
| ai_model_output | 最终内容字数、白名单finish_reason、是否回报用量 |
| ai_empty_annotation_ignored | 仅解析副本忽略已知education_checks_note:null；记录职位及字段名，原始响应仍在审计中 |
| score_batch_started / score_batch_finished | 批次序号、职位ID、批次数量及本批成功/失败数 |
| score_job_completed / score_job_failed | 具体职位ID、成功分数或错误原因、阶段及AI调用关联 |

每次调用都有独立ai_call作用域，带ai_request_id、operation（resume_profile/job_matching/connection_test）、模型、职位数量和超时；继承task_id与account_id。请求/响应JSON在同一调用编号下打印。逐职位成功记录和评分批次用量事件保存调用编号；网络失败提示中也带调用编号，便于串联HTTP摘要与所属批次。JSON日志不截断正常完整响应，控制台中的换行按JSON转义显示。

按管理端排障需求，`get_jobs::ai_io=info`输出请求和响应正文，默认`RUST_LOG=get_jobs=info`即可看到，正文会包含结构化简历资料和JD。程序脱敏Authorization、密钥字段及配置的实际密钥值，并排除reasoning_content等思考字段；不会打印HTTP认证头。日志仅用于本人私有部署排障。需要关闭正文、保留调用摘要时设置`RUST_LOG=get_jobs=info,get_jobs::ai_io=off`后重启。失败HTTP状态最多额外读取2秒、64KiB错误正文，完整JSON同样脱敏记录；非JSON、未读完或超时只记录类型/字节数/阶段，不将片段冒充完整结果。

网络失败保持`AI_*`代码；任务事件还带batch_no、stage=ai_response或assessment_validation。成功响应不等于评分通过：引用与结构校验仍可能拒绝某一职位，错误原因逐条打印。整批超时会导致该批每个职位失败，例如10条失败可能仅对应一次AI调用。已有成功评分保留，下次启动仅处理未命中有效缓存的职位。

## 管理接口请求

GET /api/tasks读取本机任务，/api/jobs读取落库职位及评分，/api/stats读取统计，/api/resumes读取已保存简历，/api/blacklists读取黑名单。这些GET均不调用AI、不访问Boss、不重新提取简历。打开页面、切换账户、显式刷新或修改数据后完整读取；任务运行中每3秒仅轮询任务、职位和统计，查看中的任务记录另读events。上一轮仍在读取时跳过本轮；结束后停止轮询，先读任务状态再读最终职位，避免遗漏末批结果。

POST /api/tasks才会创建采集、评分或首次投递任务；POST /api/delivery是投递专用入口。后台AI日志保留创建评分请求的http_request作用域，所以AI日志行中仍会出现该POST路径；它是关联上下文，不代表每条日志都重新发送了一次POST。

正常GET/HEAD完成日志降为DEBUG，异常请求仍为WARN，修改操作成功仍为INFO。需排查管理接口时可设置`RUST_LOG=get_jobs=info,get_jobs::common::request_log=debug`，请求查询参数和正文仍不会进入管理HTTP日志。AI日志与管理HTTP日志是两条独立链路。

常用代码：`AI_REQUEST_TIMEOUT` / `AI_REQUEST_FAILED`、`AI_HTTP_ERROR`、`AI_RESPONSE_TIMEOUT` / `AI_RESPONSE_READ_FAILED`、`AI_RESPONSE_TOO_LARGE`、`AI_RESPONSE_ENCODING`、`AI_HTTP_NON_JSON`、`AI_PROVIDER_ERROR`、`AI_RESPONSE_SCHEMA`、`AI_EMPTY_CONTENT`、`AI_OUTPUT_TRUNCATED`、`AI_OUTPUT_FILTERED`。

已有库无需SQL升级。重启后端后重新开启评分即可使用新请求与诊断；无需清空职位或重新上传简历。仍失败时，可凭新的HTTP状态、类型、字节数和错误代码区分服务商、代理、网络或模型协议问题。
