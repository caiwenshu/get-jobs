<script setup lang="ts">
import { dimensions, type AiConfig, type Rules } from '../types'
defineProps<{
  tab: 'model' | 'rules'
  ai: AiConfig
  rules: Rules
  keyConfigured: boolean
  busy: boolean
  desktop?: boolean
}>()
defineEmits<{ edit: []; test: [] }>()
</script>

<template>
  <section v-if="tab === 'model'" class="panel config-overview">
    <div class="panel-heading">
      <div>
        <h2>全局 AI 连接</h2>
        <p>未开启独立配置的账户使用以下已保存设置。</p>
      </div>
      <button
        type="button"
        class="button secondary"
        :disabled="busy"
        @click="$emit('edit')"
      >
        修改 AI 配置
      </button>
    </div>
    <div class="panel-body">
      <span class="pill" :class="keyConfigured ? 'green' : 'amber'">{{
        keyConfigured ? (desktop ? '本机密钥已配置' : '服务端密钥已配置') : (desktop ? '本机密钥待配置' : '服务端密钥待配置')
      }}</span>
      <dl class="config-facts">
        <div class="full">
          <dt>接口基础地址</dt>
          <dd>{{ ai.base_url || '尚未配置' }}</dd>
        </div>
        <div>
          <dt>模型名称</dt>
          <dd>{{ ai.model || '尚未配置' }}</dd>
        </div>
        <div>
          <dt>API Key</dt>
          <dd>{{ keyConfigured ? '已保存，不回显' : '尚未配置' }}</dd>
        </div>
        <div>
          <dt>每批匹配职位数</dt>
          <dd>{{ Math.min(ai.batch_size, 3) }} 个 / 批 <small>配置上限 {{ ai.batch_size }} 个；截断时自动拆小</small></dd>
        </div>
        <div>
          <dt>请求超时</dt>
          <dd>{{ ai.timeout_seconds }} 秒</dd>
        </div>
      </dl>
    </div>
    <div class="panel-footer">
      <span>点击“修改 AI 配置”可同时保存地址、模型和 API Key。</span
      ><button
        type="button"
        class="button secondary"
        :disabled="busy"
        @click="$emit('test')"
      >
        测试已保存的连接
      </button>
    </div>
  </section>
  <section v-else class="panel config-overview">
    <div class="panel-heading">
      <div>
        <h2>全局评分策略</h2>
        <p>已保存的权重与筛选门槛，按真实经历核对评分。</p>
      </div>
      <button
        type="button"
        class="button secondary"
        :disabled="busy"
        @click="$emit('edit')"
      >
        修改评分规则
      </button>
    </div>
    <div class="table-wrapper">
      <table>
        <caption class="visually-hidden">
          已保存的匹配维度权重
        </caption>
        <thead>
          <tr>
            <th scope="col">评估维度</th>
            <th scope="col">评估内容</th>
            <th scope="col">权重</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(dimension, index) in dimensions" :key="dimension.key">
            <th scope="row">{{ dimension.title }}</th>
            <td data-label="评估内容">{{ dimension.help }}</td>
            <td data-label="权重">{{ rules.weights[index] }}%</td>
          </tr>
        </tbody>
      </table>
    </div>
    <div class="panel-body">
      <dl class="config-facts">
        <div>
          <dt>高匹配分数门槛</dt>
          <dd>{{ rules.threshold }} 分</dd>
        </div>
        <div>
          <dt>核心技能最低覆盖率</dt>
          <dd>{{ rules.minimum_core_coverage }}%</dd>
        </div>
        <div>
          <dt>评分有效期</dt>
          <dd>{{ rules.validity_months }} 个月</dd>
        </div>
        <div>
          <dt>再次投递间隔</dt>
          <dd>
            {{ rules.redelivery_months }} 个月 <small>投递开放后生效</small>
          </dd>
        </div>
      </dl>
    </div>
    <div class="panel-footer">
      <span>修改规则会影响新任务的评分与缓存复用。</span>
    </div>
  </section>
</template>
