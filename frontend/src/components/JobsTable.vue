<script setup lang="ts">
import { InboxOutlined, ArrowRightOutlined } from '@ant-design/icons-vue'
import { jobStatus } from '../types'
import { utcTime } from '../api'
defineProps<{ items: any[]; label?: string }>()
defineEmits<{ show: [item: any] }>()
</script>
<template>
  <div
    v-if="items.length"
    class="table-wrapper job-table"
    tabindex="0"
    role="region"
    :aria-label="label || '职位与评分列表'"
  >
    <table>
      <caption class="visually-hidden">
        {{
          label || '职位及简历匹配结果'
        }}
      </caption>
      <thead>
        <tr>
          <th scope="col">职位 / 公司</th>
          <th scope="col">薪资与地点</th>
          <th scope="col">匹配度</th>
          <th scope="col">当前状态</th>
          <th scope="col"><span class="visually-hidden">操作</span></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="v in items" :key="v.job.id">
          <th scope="row">
            <div class="job-identity">
              <span class="company-avatar" aria-hidden="true">{{
                (v.job.company || v.job.title).slice(0, 1)
              }}</span>
              <div>
                <button
                  type="button"
                  class="job-title"
                  @click="$emit('show', v)"
                >
                  {{ v.job.title }}</button><span class="company-name">{{
                  v.job.company || '公司信息待补充'
                }}</span>
              </div>
            </div>
          </th>
          <td data-label="薪资与地点">
            <strong class="salary">{{
              v.job.salary || '薪资待确认'
            }}</strong><span class="cell-secondary">{{
              v.job.location || '地点待确认'
            }}</span>
            <span
              v-if="v.salary_filter?.reason"
              class="cell-secondary small-text"
              >{{ v.salary_filter.reason }}</span
            >
          </td>
          <td data-label="匹配度">
            <div v-if="v.matching" class="score-cell">
              <span :class="{ 'high-score': v.eligible_preview }"
                >{{ v.matching.score }}<small> / 100</small></span
              >
              <div class="score-track" aria-hidden="true">
                <i
                  :style="{ width: `${v.matching.score}%` }"
                  :class="{ green: v.eligible_preview }"
                ></i>
              </div>
            </div>
            <span v-else class="cell-secondary">尚未评分</span>
            <span v-if="v.matching?.result?.core_coverage" class="cell-secondary small-text">
              {{ v.current ? '核心技能' : '历史核心技能' }} {{ v.matching.result.core_coverage.percentage }}% / 门槛 {{ v.matching.result.core_coverage.minimum }}%
            </span>
          </td>
          <td data-label="当前状态">
            <span class="pill" :class="jobStatus(v).tone">{{
              jobStatus(v).label
            }}</span><span class="cell-secondary small-text">{{
              v.salary_filter?.reason
                ? '当前不参与评分与候选'
                : v.matching
                  ? utcTime(v.matching.evaluated_at).split(' ')[0]
                  : '等待简历匹配'
            }}</span>
          </td>
          <td data-label="操作">
            <button type="button" class="text-button" @click="$emit('show', v)">
              查看详情 <ArrowRightOutlined aria-hidden="true" />
            </button>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
  <div v-else class="empty-state">
    <span class="empty-icon"><InboxOutlined aria-hidden="true" /></span
    ><strong>还没有符合条件的职位</strong>
    <p>先采集职位，再根据简历进行匹配评分。</p>
  </div>
</template>
