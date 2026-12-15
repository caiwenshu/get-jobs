# 工作台累计统计

工作台顶部单列“累计概况”，下方保留原来的“今日概况”。所有数字按当前Boss账户隔离，从后端SQL聚合读取，不用页面已加载的最多1000条职位或最近200条投递记录推算。

| 卡片 | 数据口径 |
|---|---|
| 累计入库职位 | 当前账户jobs全部行数，包含active/closed；相同平台职位ID重采更新原记录，不重复增加 |
| 累计投递成功 | 当前账户delivery_attempts中state=sent的尝试次数，覆盖全部日期，包含人工核验为已发送的记录 |

投递累计不含reserved、attempting、unknown、existing或failed。按重投规则在未来再次真实发送成功，会再增加一次，不是按平台职位ID终身去重。手动核验与自动回执在账本中仍可区分。

“累计入库”是当前保存的数据规模；本人清除职位数据会减少或归零。清理采集数据保留投递账本，因此不会把累计投递成功一起归零。没有投递账本表时显示“—”和未准备说明，不伪装成成功0次；其他数据库错误继续向页面报告。

GET /api/stats?account_id=...在既有今日字段之外返回：

```json
{"totals":{"jobs":1003,"delivery_sent":17}}
```

缺少账本时delivery_sent为null、delivery_enabled=false。已有date/timezone/new_jobs/events/delivery字段含义不变，今日仍以Asia/Shanghai自然日计算。新增统计不发AI请求、不访问Boss、不修改评分或投递状态，也不要求升级表结构。
