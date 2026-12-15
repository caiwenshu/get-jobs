# macOS 桌面版：实现与验收

截至2026年12月10日，已实现SQLite业务适配、Tauri宿主、随包管理页面和专用Chrome、数据库密钥维护及一致性备份。安装包与原生运行验收记录在本文末尾。Web与桌面现在均使用SQLite，默认使用不同数据文件。开发者本人已有的真实记录通过[私人迁移工具](developer-data.md)显式保留；普通用户安装时仍从空业务库开始，安装包不携带私人数据。

## 安装和首次使用

- 目标系统为macOS 13及以上；Chrome for Testing 159.0.8154.59的最低系统版本为13.0，因此安装包按此限制。当前Intel Mac产出x86_64版本，Apple Silicon需要使用对应架构单独构建和验证。
- 安装包包含前端、Rust业务服务、SQLite引擎与专用浏览器。用户不用安装Rust、Node.js、MySQL、SQLite命令行或Chrome；Boss和AI请求仍需网络和本人的账户。
- 打开DMG，将Get Jobs.app拖入应用程序，再启动。当前采用本机临时签名，未经过Apple Developer ID签名和公证，不是可直接宣称已完成Gatekeeper分发验收的正式发布包。
- 页面中先添加Boss账户、导入简历，保存AI连接。在“AI与评分规则 → 修改 AI 配置”将实际密钥与地址、模型一起保存，账户独立配置可设置自己的密钥。
- 打开账户浏览器扫码登录，再依次主动采集、评分、检查候选和文案，最后主动投递。启动应用、关闭窗口、导入简历和备份均不自动触发投递。

## 目录与边界

```text
backend/       共用Rust业务、API与数据库层
frontend/      共用Vue 3/TypeScript管理界面
desktop/       Tauri宿主、资源锁定清单、构建脚本和图标
```

桌面宿主直接链接backend库，不启动cargo、Node或外置后端程序。Rust绑定127.0.0.1的可用随机端口，管理窗口加载同源页面，避免与Web版8080冲突。仍执行回环Host与页面令牌检查；没有开放任意CORS或为远程页面授予Tauri原生权限。职位链接交给系统浏览器，Boss采集/投递使用账户专属Chrome/CDP。

资源从安装包读取，写入目录与源码目录无关，不读取backend/.env。默认路径由Tauri按应用标识解析：

```text
~/Library/Application Support/com.linggan.get-jobs/
  jobs.sqlite3             17张业务表
  jobs.sqlite3-wal / -shm  运行期间的SQLite文件
  desktop.lock             同数据目录单实例锁
  browsers/<账户UUID>/     账户独立浏览器资料
  backups/                 页面主动生成的业务备份
  diagnostics/             有界的诊断元数据，不含原始日志正文
~/Library/Logs/com.linggan.get-jobs/
  get-jobs.<日期>.log       按日保留最多14个日志文件
```

数据和日志目录权限设为本人可访问。API Key统一保存在SQLite的ai_configs.api_key列，配置中的api_key_env仅保留为旧数据兼容标识；Web和桌面均不从同名环境变量、文件或钥匙串读取密钥。页面不会返回实际密钥，完整数据库备份包含密钥。

诊断可使用绝对路径GET_JOBS_DESKTOP_DATA_DIR指定隔离的数据目录，此时日志也放到该目录下的logs。普通启动不需要配置此变量。

## SQLite业务适配

backend默认即SQLite，不再选择业务数据库特性。desktop特性仅增加本机管理接口；developer-transfer仅供一次性只读导入旧MySQL，默认Web和桌面不启用。

- db/backend.rs统一Database、DbPool、DbConnection，仍使用SQLx的具体数据库编解码；专有SQL用两份显式语句选择，不在运行时盲目替换字符串。
- 独立schema为backend/sql/get_jobs_sqlite.sql，覆盖配置、简历和事实缓存、职位快照、任务、提示词、评分审计、匹配及投递账本17张表。字段和表说明写为SQL注释；无SQL外键、无_sqlx_migrations。
- 新空库创建17张业务表及PRAGMA user_version=3；已有版本1/2事务升级到3，在ai_configs增加密钥列，版本2复制已引用的旧密钥，保留旧表，不改变任务或评分、投递历史。未标记版本但已有表、新版本库、缺失业务表都会拒绝覆盖。Web共用同一SQLite初始化和升级逻辑；不在启动时修改任务。
- JSON以有效JSON文本保存；UTC日期时间统一由SQLx编码。冲突更新、JSON更新、生成列、二进制正文比较及审计联合查询统一使用SQLite SQL。
- SQLite采用WAL、FULL同步、10秒busy_timeout；写事务使用BEGIN IMMEDIATE，与唯一任务占位、职位/招聘者投递占位配合。事务不跨AI或浏览器网络等待。
- SQLite更新表达式读取更新前的值，投递收尾显式按原reserved状态释放占位；原attempting转unknown并保留额度和去重约束。
- 保留简历/JD/规则/提示词缓存身份、账户隔离、北京时间额度口径。清理职位仍保留投递账本和成功累计。

## 生命周期与异常处理

宿主先验证资源、锁定当前数据目录、连接本地库并绑定端口，再打开管理窗口。重复启动不产生第二个执行器；启动失败以原生对话框显示原因。浏览器仍只由用户操作按需启动，既不复制本人系统Chrome资料，也不改变平台验证规则。

退出时通知任务取消、禁止新浏览器、最多等待执行器30秒，再有界关闭所拥有浏览器、HTTP服务和数据库。尚不能确认的投递保留账本；不在下次启动时补发。异常退出留下的活动任务可在页面主动停止，由既有停止逻辑收尾，不在启动时扫描修复或恢复任务。

## 备份、恢复与旧库

“备份业务数据”使用VACUUM INTO生成一致快照，包含已提交的WAL内容；不是直接复制运行中的主文件。备份含全部账户、简历、AI审计及投递账本，包含AI密钥，不含浏览器登录资料。备份仅用于本人恢复，请保存在个人目录。

分享故障信息使用“AI与评分规则 → 故障诊断 → 导出诊断文件”。原生保存对话框选择位置，生成最近72小时、最多5,000条诊断元数据的JSON，不上传文件、不读取业务正文或原始日志。与数据库备份用途不同，详见[开发与诊断说明](desktop-diagnostics.md)。

当前恢复为人工文件操作，尚无应用内恢复按钮：完全退出应用，先保留整份现有数据目录副本；在一个新的空数据目录放入完整备份并命名jobs.sqlite3，再启动核对账户、评分和投递记录。可使用上述诊断变量先在隔离目录核对，确认后再切换。不要将新主文件与旧-wal/-shm混用。浏览器需重新扫码，密钥随数据库恢复，不需另行复制凭据文件。

MySQL不会被普通启动流程自动导入或修改。开发者的显式私人迁移复制17张表，逐表校验记录和内容，保留sent/unknown、去重占位、额度及事件序列，不只导入职位和评分。启用时备份旧空库，并拒绝覆盖已有不同业务数据；详见[开发者私人历史](developer-data.md)。同一个安装包在其他用户电脑仍创建空库，不包含开发者账户、简历、评分或投递历史。

## 开发和构建

开发机需要Rust稳定版、Xcode、Node.js及pnpm，用户安装包不需要这些工具：

```sh
pnpm --dir frontend install --frozen-lockfile
node desktop/scripts/build.mjs dev
node desktop/scripts/build.mjs build
```

正式打包统一使用上述build入口，每次开始自动增加补丁版本，例如0.1.0→0.1.1→0.1.2。版本同步写入Tauri配置、前后端package/Cargo清单及两份Cargo.lock，仅更新本项目包，不改变第三方依赖版本。页面侧栏显示构建时注入的完整版本，macOS应用信息与诊断中的版本保持一致；打包结束会核对实际.app版本。

dev和日常cargo run/pnpm build不分配新版本。正式打包失败不回退已分配版本，重新执行build会继续递增；只重试同一已编译产物的封装则保留该产物版本。版本文件的修改应随对应源码一起保留。脚本使用构建锁阻止并行打包，已退出进程留下的锁可自动回收；版本文件不同步时会在改写前报错。直接调用底层Tauri CLI不经过版本分配，日常出包应使用build脚本。

脚本先下载browser-lock.json中锁定的官方Chrome归档，检查已登记的SHA256、Mach-O架构，构建前端，再签名嵌套浏览器并调用固定版本Tauri CLI。资源是构建产物，不提交浏览器二进制和个人数据；下载的版本、平台及SHA256写入browser-manifest.json。仅锁定了版本的未验证架构仍需单独核验和登记校验和。

日常Web开发仍用Rust与Vite热更新。上述dev命令先构建前端，当前桌面窗口读取frontend/dist，不直接连接Vite；页面修改后需重新构建前端并刷新窗口。桌面依赖原生窗口、SQLite、数据库密钥和随包浏览器，发布前必须单独联调。使用GET_JOBS_DESKTOP_DATA_DIR指定全新测试目录可避免影响本人历史，具体命令和检查顺序见[开发与诊断](desktop-diagnostics.md)。

本机临时签名使用“-”。正式分发需配置本人的Apple签名与公证，包含嵌套Chrome的签名和所需权限，不能将本机临时签名当成正式公证。安装包输出desktop/target/release/bundle/。不要将backend/data、个人.env、SQLite文件或真实浏览器资料加入资源清单。

Web按README直接使用SQLite启动。共享数据层验证：

```sh
cargo test --manifest-path backend/Cargo.toml --features desktop --test sqlite_storage
cargo check --manifest-path desktop/Cargo.toml
```

## 验证记录与剩余工作

已通过：

- SQLite业务集成测试3项：空目录建库及重启保留、双账户隔离、配置/简历/事实和评分缓存、并发同职位预占、reserved释放与unknown保护、审计查询、清理保留投递成功累计；未标记/过新库拒绝覆盖；备份完整性与页面令牌校验。
- 原MySQL构建与Rust单元测试137项通过；12项原生/独立环境测试未在通用测试中执行。新增随包Chrome本地空白页验证单独执行，不访问Boss。
- 前端生产构建及7项Playwright测试通过：密钥抽屉、保存后清空、备份路径、Web配置兼容、原编辑流程及累计统计。

Intel安装包已生成：Get Jobs.app约685.64 MiB、DMG约329.03 MiB；codesign严格验证与DMG校验通过。将最终.app复制到源码目录之外，在全新数据目录成功启动原生WKWebView；本机API完成虚构账户保存、累计统计和一致备份。源资源和最终.app内的Chrome均已通过独立空白页/CDP/归属检查与关闭。SQLite全目标测试含137项单元及适用独立测试通过，严格Clippy通过；另5项登录/PDF测试通过，1项本人PDF可选用例跳过。PDF使用兼容构建、主线程及Worker的Promise.withResolvers补充，并以缺少新Promise API的场景验证。开发者私人迁移已实际通过17表校验并启用，本机历史与公开安装包保持分离。尚待：应用内恢复、Apple Silicon实机、Apple正式签名公证，以及无开发环境的新macOS电脑验收。真实Boss采集、AI评分及1个候选投递由本人独立验收，不在打包测试中联系HR；Windows和猎聘不在首版范围内。

诊断导出更新后已重建Intel包（.app约685.94MiB、DMG约329.10MiB），再次通过签名完整性、DMG校验与私人资源检查；空目录实际启动验证诊断初始化、接口令牌检查和空业务库。新增诊断/SQLite/页面测试及原生保存窗口尚待人工验收的边界见[验证记录](verification.md#2026年12月9日桌面诊断导出与开发流程)。

参考：[Tauri资源打包](https://v2.tauri.app/develop/resources/)、[macOS Webview](https://v2.tauri.app/reference/webview-versions/)、[SQLite WAL](https://www.sqlite.org/wal.html)、[VACUUM INTO](https://www.sqlite.org/lang_vacuum.html)、[Chrome for Testing](https://googlechromelabs.github.io/chrome-for-testing/)。
