# README 页面截图

这里的PNG来自本项目实际前端，所有账户、公司、简历、评分和投递记录均为合成演示数据。截图不读取真实数据库、账户浏览器或简历文件，也不访问Boss和AI服务。

在仓库根目录执行：

```sh
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend screenshots:readme
```

需要本机Chrome。命令构建前端，在127.0.0.1:8099启动独立静态预览，以Playwright拦截全部API并拒绝非本机网络与所有写请求，然后生成workbench.png、matching.png、matching-details.png、score-audit.png和delivery.png。首页展示四个页面，技能依据明细通过链接查看。预览由截图任务自动关闭，不需要启动Rust、MySQL或登录Boss。

固定演示日期为2026-12-10。演示数据与导航流程位于frontend/scripts/readme-screenshots.ts；不要改成个人业务接口或在真实投递页面点击启动。
