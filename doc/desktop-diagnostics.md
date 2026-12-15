# 桌面开发、打包与故障诊断

日常开发继续复用backend与frontend；发布前验证桌面专有能力，再构建安装包。Web和桌面均使用SQLite，默认数据文件独立，不会因打包自动同步。

## 开发流程

从仓库根目录执行，两个终端分别运行：

```sh
# 终端1：原Web后端，读取已配置的backend/.env
cargo run --manifest-path backend/Cargo.toml --locked

# 终端2：前端Vite，代理API到Web后端
pnpm --dir frontend dev
```

普通页面、评分规则和共用Rust逻辑可以沿用此流程。AI调用与真实投递仍有实际副作用，联调优先使用合成数据及本地模拟服务。

桌面联调需要覆盖SQLite、原生保存对话框、数据库密钥、应用退出、随包Chrome路径和资源：

```sh
# 单独测试目录；不会读取本人已迁移的桌面业务库
GET_JOBS_DESKTOP_DATA_DIR="$(mktemp -d /private/tmp/get-jobs-desktop-dev.XXXXXX)" node desktop/scripts/build.mjs dev

# 完成联调后生成当前Mac架构的安装包
node desktop/scripts/build.mjs build
```

dev脚本先构建前端，当前桌面窗口读取frontend/dist，尚未接Vite热更新。修改页面后重新执行pnpm --dir frontend build并刷新窗口；Rust修改由Tauri开发进程重新编译。dev不递增版本；正式build每次自动递增补丁版本，失败也保留已分配版本号，产物位于desktop/target/release/bundle/。应用信息、侧栏及诊断中的版本随本轮构建同步。安装包不含开发者数据库或调试日志；普通用户首启为空业务库。本人真实记录继续保存在自己的应用数据目录。

发布前应在隔离目录完成启动、资料保存、浏览器启动/关闭、PDF导入、诊断导出及退出检查。真实评分和联系HR由本人另外验收。macOS包需要对应架构；Windows仍需另行适配和构建，不能直接把DMG当成Windows客户端。

## 使用者导出

1. 记录出错时间和操作步骤，保留页面可见的错误提示。
2. 打开“AI与评分规则 → 故障诊断”，点击“导出诊断文件”。
3. 在系统保存对话框选择位置，保存get-jobs-diagnostics-时间-编号.json；取消不会写文件。为避免误覆盖，已有同名文件会拒绝写入，请另选名称。
4. 手动把JSON及复现步骤发给开发者。程序不自动上传、发送邮件或共享数据。

文件包含：当前应用版本与构建时间、操作系统及架构、随包浏览器版本、SQLite schema版本，以及最近72小时内仍保留的最新5,000条运行元数据。事件含UTC时间、源码模块/行号、固定事件名、错误码、HTTP状态/耗时、任务/请求/AI请求/投递尝试编号、浏览器步骤/页面类型/登录状态、AI输出长度/结束原因、发送回执计数等白名单字段。API路径使用模板，如/api/accounts/{id}/login，不保留实际路径参数或查询参数。

不包含：普通原始日志、数据库或备份、简历、职位正文、问候或聊天、AI请求/响应正文、Cookie、API Key、模型端点、绝对路径及完整网页URL。自由文本message/error/reason不进入诊断文件。新字段默认不导出；新增事件和枚举需要同步维护backend/src/diagnostics.rs白名单。为保留关联关系，随机UUID会保留；收到文件后仍应按故障资料管理。

truncated表示超出条数只保留最新记录，skipped_records表示损坏/超长/不支持的记录被跳过，recording_errors表示本次进程内发生写入失败。日志不足时文件仍可导出环境信息。这些计数用于识别资料是否完整；导出不代表已确认根因。

## 本机日志与诊断流

```text
~/Library/Logs/com.linggan.get-jobs/
  get-jobs.<日期>.log
~/Library/Application Support/com.linggan.get-jobs/
  diagnostics/diagnostic-时间-编号.jsonl
```

普通文本日志按日轮转，最多14个文件，仅供本人本机调试。桌面默认关闭get_jobs::ai_io正文；开发者显式设置RUST_LOG时可以开启，普通日志仍可能包含业务内容，请勿直接整包发给他人。原Web端AI日志配置保持不变，见[AI交互日志](ai-transport.md)。

诊断层独立保留本项目INFO/WARN/ERROR事件的白名单元数据，不因普通日志配置RUST_LOG=warn而丢失INFO步骤；不会记录依赖库或AI正文目标的事件。

可分享诊断流独立写入diagnostics目录，每文件最多2MiB、最多14个文件；导出再次按字段白名单过滤。macOS目录权限0700，文件0600。只清理自身严格命名的轮转文件，不删除其他文件。退出后保留，重启可导出仍在时间范围的历史；旧版本未记录的过程不会从原始日志补转。

GET_JOBS_DESKTOP_DATA_DIR指定隔离目录时，诊断放在其中的diagnostics，普通日志放在logs。普通安装无需设置环境变量。

界面无法启动时没有可点击的导出按钮；可先提供原生错误对话框及出错时间。若diagnostics目录已生成，可在退出后手动分享该目录下的JSONL；不要附带数据库、browsers或普通logs目录。创建数据目录/初始化诊断前的错误、前端JS异常和系统崩溃转储不在当前诊断流的覆盖范围。

## 实现与验证

- backend/src/diagnostics.rs：独立tracing层、元数据过滤、轮转、历史读取和JSON输出；不读取SQL业务正文或AI审计。
- desktop/src/main.rs：注册诊断层和系统保存对话框；与普通日志使用独立过滤器，导出过滤不干扰开发者原有日志。
- POST /api/desktop/diagnostics/export：仅桌面启用，受既有回环Host和X-App-Token约束，返回保存回执，不向前端返回整份诊断内容；不改写业务记录。
- frontend/src/components/DesktopSettings.vue：保存、取消、错误与重试反馈，导出等待期间防止重复点击。
- 测试使用临时合成文件和空SQLite库：校验敏感正文排除、关联编号保留、重启保留、文件/条数上限、损坏与符号链接排除、不可覆盖、令牌校验、取消及前端重试；不使用本人真实职位或投递记录。

诊断文件是排错资料，不能用于恢复业务数据。保留评分和投递历史请使用“备份业务数据”，详见[桌面版](desktop-plan.md)及[私人历史保留](developer-data.md)。
