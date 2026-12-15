<script setup lang="ts">
import { cityName, type Account } from '../types'
import { salaryName } from '../data/bossSalary'
defineProps<{ account?: Account; busy: boolean }>()
defineEmits<{ edit: []; create: [] }>()
</script>

<template>
  <section class="panel config-overview">
    <div class="panel-heading">
      <div>
        <h2>当前账户配置</h2>
        <p>{{ account?.name || '尚未选择账户' }}</p>
      </div>
      <button
        v-if="account"
        type="button"
        class="button secondary"
        :disabled="busy"
        @click="$emit('edit')"
      >
        修改当前账户
      </button>
    </div>
    <div v-if="account" class="panel-body">
      <h3 class="config-group-title">搜索偏好</h3>
      <dl class="config-facts">
        <div>
          <dt>工作城市</dt>
          <dd>{{ cityName(account.config.city_code) }}</dd>
        </div>
        <div>
          <dt>期望月薪</dt>
          <dd>{{ salaryName(account.config) }}</dd>
        </div>
        <div class="full">
          <dt>职位关键词</dt>
          <dd>
            <span
              v-for="word in account.config.keywords"
              :key="word"
              class="pill muted"
              >{{ word }}</span
            >
          </dd>
        </div>
      </dl>
      <p class="field-hint">薪资与城市一样按名称选择，保存后下次任务生效；采集后仍按月薪区间交集复核。</p>
      <h3 class="config-group-title">采集与匹配</h3>
      <dl class="config-facts">
        <div>
          <dt>单轮采集上限</dt>
          <dd>{{ account.config.max_jobs }} 个职位</dd>
        </div>
        <div>
          <dt>随机访问间隔</dt>
          <dd>
            {{ account.config.delay_min_seconds }}～{{
              account.config.delay_max_seconds
            }}
            秒
          </dd>
        </div>
        <div>
          <dt>最大滚动次数</dt>
          <dd>{{ account.config.max_scrolls }} 次</dd>
        </div>
        <div>
          <dt>单轮最长时间</dt>
          <dd>{{ account.config.max_run_minutes }} 分钟</dd>
        </div>
        <div>
          <dt>每日投递限额</dt>
          <dd>
            {{ account.config.daily_delivery_limit }} 个
            <small>投递开放后生效</small>
          </dd>
        </div>
        <div>
          <dt>AI 连接</dt>
          <dd>
            {{
              account.config.ai_override
                ? `独立配置 · ${account.config.ai_override.model}`
                : '继承全局配置'
            }}
          </dd>
        </div>
        <div>
          <dt>评分策略</dt>
          <dd>
            {{
              account.config.rules_override
                ? `独立规则 · 门槛 ${account.config.rules_override.threshold} 分`
                : '继承全局规则'
            }}
          </dd>
        </div>
      </dl>
    </div>
    <div v-else class="empty-state compact">
      <strong>先添加 Boss 账户</strong>
      <p>账户保存后，可打开专属浏览器扫码登录。</p>
      <button
        type="button"
        class="button primary"
        :disabled="busy"
        @click="$emit('create')"
      >
        新增 Boss 账户
      </button>
    </div>
  </section>
</template>
