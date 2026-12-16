<script setup lang="ts">
import { onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { request } from '../api'
import { dimensions, type AiConfig, type Rules } from '../types'
const props = defineProps<{
  tab: 'model' | 'rules'
  ai: AiConfig
  accountAi?: AiConfig | null
  rules: Rules
  keyConfigured: boolean
  busy: boolean
  desktop?: boolean
}>()
defineEmits<{ edit: []; editAccountAi: [] }>()

const connectionTest = shallowRef<AbortController>()
const testResult = ref<{ message: string; failed: boolean }>()

function cancelConnectionTest() {
  const current = connectionTest.value
  connectionTest.value = undefined
  current?.abort()
}

async function testConnection() {
  if (connectionTest.value || props.busy) return
  const controller = new AbortController()
  connectionTest.value = controller
  testResult.value = undefined
  // Allow the backend to report the provider's configured timeout first.
  const timeout = setTimeout(() => controller.abort(), (props.ai.timeout_seconds + 5) * 1000)
  try {
    const result = await request<{ ok?: boolean }>('/ai/test', 'POST', undefined, controller.signal)
    if (result?.ok !== true) throw new Error('连接测试未收到有效的成功响应，请重试。')
    if (connectionTest.value === controller) testResult.value = { message: '已保存的模型连接测试通过', failed: false }
  } catch (error) {
    if (connectionTest.value === controller) {
      const message = controller.signal.aborted
        ? '等待连接测试结果超时，请检查 AI 接口地址或网络后重试。'
        : error instanceof Error ? error.message : '连接测试失败，请重试。'
      testResult.value = { message, failed: true }
    }
  } finally {
    clearTimeout(timeout)
    if (connectionTest.value === controller) connectionTest.value = undefined
  }
}

watch([() => props.tab, () => props.ai], () => {
  cancelConnectionTest()
  testResult.value = undefined
})
onBeforeUnmount(cancelConnectionTest)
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
      <div v-if="accountAi" class="note">
        <span>当前账户使用独立 AI · {{ accountAi.model }}。</span>
        <template v-if="!accountAi.has_api_key">
          <span>请为当前账户填写并保存 API Key，或关闭「单独配置 AI」。</span>
          <button type="button" class="text-button" :disabled="busy" @click="$emit('editAccountAi')">修改账户 AI 配置</button>
        </template>
      </div>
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
      <span v-if="testResult" :role="testResult.failed ? 'alert' : 'status'">{{ testResult.message }}</span>
      <span v-else>点击“修改 AI 配置”可同时保存地址、模型和 API Key。</span>
      <button
        v-if="connectionTest"
        type="button"
        class="button quiet"
        @click="cancelConnectionTest"
      >
        取消连接测试
      </button>
      <button
        type="button"
        class="button secondary"
        :disabled="busy || !!connectionTest"
        :aria-busy="!!connectionTest"
        @click="testConnection"
      >
        {{ connectionTest ? '正在测试连接…' : '测试已保存的连接' }}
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
