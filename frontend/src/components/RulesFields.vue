<script setup lang="ts">
import { computed } from 'vue'
import { dimensions, type Rules } from '../types'
defineProps<{ prefix: string; autofocus?: boolean }>()
const model = defineModel<Rules>({ required: true })
const total = computed(() =>
  model.value.weights.reduce((sum, n) => sum + Number(n || 0), 0),
)
</script>

<template>
  <div class="weights-heading">
    <span>匹配维度权重</span
    ><span class="pill" :class="total === 100 ? 'green' : 'muted'"
      >合计 {{ total }} / 100</span
    >
  </div>
  <div
    class="table-wrapper weights-table"
    tabindex="0"
    role="region"
    :aria-label="`${prefix}评分权重`"
  >
    <table>
      <caption class="visually-hidden">
        匹配维度及权重，五项合计必须为100
      </caption>
      <thead>
        <tr>
          <th scope="col">评估维度</th>
          <th scope="col">评估内容</th>
          <th scope="col">权重</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="(d, i) in dimensions" :key="d.key">
          <th scope="row">{{ d.title }}</th>
          <td data-label="评估内容">{{ d.help }}</td>
          <td data-label="权重">
            <label class="visually-hidden" :for="`${prefix}-${d.key}`"
              >{{ d.title }}权重</label
            >
            <div class="input-unit small">
              <input
                :id="`${prefix}-${d.key}`"
                v-model.number="model.weights[i]"
                :autofocus="autofocus && i === 0"
                :name="d.key"
                type="number"
                :min="i < 2 ? 1 : 0"
                max="100"
                required
              /><span>%</span>
            </div>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
  <div class="field-grid rules-limits">
    <div class="field">
      <label :for="`${prefix}-threshold`">高匹配分数门槛</label>
      <div class="input-unit">
        <input
          :id="`${prefix}-threshold`"
          v-model.number="model.threshold"
          name="threshold"
          type="number"
          min="0"
          max="100"
          step="0.1"
          required
        /><span>分</span>
      </div>
    </div>
    <div class="field">
      <label :for="`${prefix}-coverage`">核心技能最低覆盖率</label>
      <div class="input-unit">
        <input
          :id="`${prefix}-coverage`"
          v-model.number="model.minimum_core_coverage"
          name="minimum_core_coverage"
          :aria-describedby="`${prefix}-coverage-help`"
          type="number"
          min="0"
          max="100"
          required
        /><span>%</span>
      </div>
      <span :id="`${prefix}-coverage-help`" class="field-hint">独立于总分：满足计 1、部分满足计 0.5、未找到证据计 0，除以核心技能项数计算。逐项证据可在评分审计中核查。</span>
    </div>
    <div class="field">
      <label :for="`${prefix}-validity`">评分有效期</label>
      <div class="input-unit">
        <input
          :id="`${prefix}-validity`"
          v-model.number="model.validity_months"
          name="validity_months"
          type="number"
          min="1"
          max="120"
          required
        /><span>个月</span>
      </div>
      <span class="field-hint">默认一年；简历或职位内容变化会提前失效。</span>
    </div>
    <div class="field">
      <label :for="`${prefix}-redelivery`">再次投递间隔</label>
      <div class="input-unit">
        <input
          :id="`${prefix}-redelivery`"
          v-model.number="model.redelivery_months"
          name="redelivery_months"
          type="number"
          min="1"
          max="120"
          required
        /><span>个月</span>
      </div>
      <span class="field-hint">满间隔且重新评分才可联系新招聘者；已有会话仍由本人跟进。</span>
    </div>
  </div>
</template>
