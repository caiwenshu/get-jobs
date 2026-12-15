<script setup lang="ts">
import { computed, useId } from 'vue'
const props = defineProps<{ result: any }>()
const headingId = useId()
const report = computed(() => props.result?.core_coverage)
interface Skill {
  name: string
  status: 'matched' | 'partial' | 'missing'
  reason: string
  jd_evidence: string
  resume_evidence: string | null
}
const skills = computed<Skill[]>(() => props.result?.assessment?.core_skills || [])
const detailed = computed(() => report.value?.protocol === 'core-skills-v1' && skills.value.length > 0)
const labels: Record<string, string> = { matched: '满足', partial: '部分满足', missing: '未找到证据' }
const points: Record<string, number> = { matched: 1, partial: 0.5, missing: 0 }
const sources: Record<string, string> = { resume: '简历正文', declared_technology: '本人确认技术', declared_practice: '本人补充实践', none: '未引用' }
</script>

<template>
  <section class="core-coverage">
    <div class="coverage-heading">
      <h3 :id="headingId">核心技能覆盖率与依据</h3>
      <strong class="coverage-percentage">{{ detailed ? report.percentage : result?.assessment?.core_skill_coverage ?? '未记录' }}<small v-if="detailed || result?.assessment?.core_skill_coverage != null">%</small></strong>
    </div>
    <template v-if="detailed">
      <p class="coverage-gate" :class="{ passed: report.passed }">
        {{ report.passed ? '技能覆盖率已达标' : '核心技能覆盖率不足' }}：{{ report.percentage }}%
        {{ report.passed ? '≥' : '＜' }} 本次评分门槛 {{ report.minimum }}%。
        <span>总分及其他条件单独判断。</span>
      </p>
      <p class="coverage-formula">
        （满足 {{ report.matched }} 项 × 1 ＋ 部分满足 {{ report.partial }} 项 × 0.5）÷ {{ report.total }} 项 × 100% ≈ <strong>{{ report.percentage }}%</strong>
      </p>
      <p class="coverage-explanation">
        满足计 1，部分满足计 0.5，未找到证据计 0；各项等权，四舍五入取整数。共 {{ report.total }} 项，取得 {{ report.earned }} 份覆盖，{{ report.missing }} 项未找到证据。仅包含岗位核心必需技能，优先项不计入分母。
      </p>
      <div class="coverage-table-wrap" tabindex="0" role="region" :aria-labelledby="headingId">
        <table class="coverage-table">
          <caption class="visually-hidden">核心技能逐项判断、计入份额与原文依据</caption>
          <thead><tr><th scope="col">核心技能要求</th><th scope="col">满足情况 / 计入份额</th><th scope="col">判断理由与原文证据</th></tr></thead>
          <tbody>
            <tr v-for="(skill, index) in skills" :key="index">
              <th scope="row">{{ index + 1 }}. {{ skill.name }}</th>
              <td data-label="满足情况 / 计入份额">
                <span class="coverage-state" :class="skill.status">{{ labels[skill.status] || skill.status }}</span>
                <span class="coverage-points">{{ points[skill.status] ?? '未记录' }} / 1</span>
              </td>
              <td data-label="判断理由与原文证据">
                <p class="coverage-reason">{{ skill.reason }}</p>
                <div class="coverage-quote"><span>职位原文</span><blockquote>{{ skill.jd_evidence }}</blockquote></div>
                <div class="coverage-quote"><span>{{ sources[result?.core_skill_sources?.[index]] || '简历原文' }}<template v-if="skill.status === 'missing' && skill.resume_evidence">（反向对照，计 0）</template></span><blockquote>{{ skill.resume_evidence || '未找到对应简历证据，不代表候选人一定不会。' }}</blockquote></div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <p class="coverage-footnote">技能提取和满足情况由 AI 判断，百分比由 Rust 按明细计算。可重点核查是否漏项、重复拆分或证据不支持结论，再通过评分审计中的提示词版本调整；历史结果保留当时的明细和门槛。</p>
    </template>
    <p v-else class="coverage-legacy">历史估计值，未记录逐项技能明细，无法还原这个百分比的计算依据。请手动重新评分以生成可复核的明细；原评分记录会保留。</p>
  </section>
</template>

<style scoped>
.core-coverage { margin-block: 22px; min-inline-size: 0; color: #344054; }
.coverage-heading { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; }
.coverage-heading h3 { margin: 0; font-size: 1rem; }
.coverage-percentage { font-size: 1.6rem; color: #4e4bd6; font-variant-numeric: tabular-nums; }
.coverage-percentage small { margin-inline-start: 2px; font-size: .85rem; }
.coverage-gate { background: #fffaeb; color: #854a0e; border-radius: 8px; padding: 10px 12px; font-size: .8rem; line-height: 1.7; }
.coverage-gate.passed { background: #ecfdf3; color: #186346; }
.coverage-gate span { display: block; }
.coverage-formula { padding: 12px; background: #f5f5ff; border: 1px solid #e5e4fb; border-radius: 8px; font-size: .85rem; line-height: 1.9; overflow-wrap: anywhere; }
.coverage-explanation, .coverage-footnote, .coverage-legacy { font-size: .78rem; line-height: 1.8; color: #596375; }
.coverage-legacy { padding: 12px; border: 1px dashed #c9cfdd; border-radius: 8px; }
.coverage-table-wrap { overflow: auto; max-inline-size: 100%; max-block-size: 38rem; border: 1px solid #e6e9f0; border-radius: 10px; container-type: inline-size; }
.coverage-table-wrap:focus-visible { outline: 2px solid #5a55d6; outline-offset: 2px; }
.coverage-table { display: table; table-layout: fixed; inline-size: 100%; border-collapse: separate; border-spacing: 0; }
.coverage-table thead { display: table-header-group; position: sticky; inset-block-start: 0; z-index: 3; }
.coverage-table tbody { display: table-row-group; }
.coverage-table tr { display: table-row; padding: 0; }
.coverage-table :is(th, td) { display: table-cell; padding: 12px; vertical-align: top; overflow-wrap: anywhere; white-space: normal; border-block-end: 1px solid #e6e9f0; }
.coverage-table td::before { content: none; }
.coverage-table thead th { background: #f8f9fc; }
.coverage-table thead th:first-child { inline-size: 20%; }
.coverage-table thead th:nth-child(2) { inline-size: 23%; }
.coverage-table tbody th { position: sticky; inset-inline-start: 0; background: #fff; z-index: 1; }
.coverage-state { display: inline-block; padding: 2px 7px; border-radius: 5px; color: #465263; background: #eef1f5; font-size: .75rem; }
.coverage-state.matched { color: #186346; background: #ecfdf3; }
.coverage-state.partial { color: #854a0e; background: #fffaeb; }
.coverage-points { display: block; margin-block-start: 5px; font-variant-numeric: tabular-nums; }
.coverage-reason { margin: 0 0 12px; }
.coverage-quote { margin-block: 10px; }
.coverage-quote > span { color: #596375; font-size: .7rem; }
.coverage-quote blockquote { margin: 3px 0 0; padding: 6px 9px; border-inline-start: 2px solid #d5d9e5; background: #f8f9fc; white-space: pre-wrap; line-height: 1.8; }
@container (width < 600px) {
  .coverage-table, .coverage-table tbody, .coverage-table tr, .coverage-table :is(th, td) { display: block; inline-size: 100%; }
  .coverage-table thead { display: none; }
  .coverage-table tbody tr { border-block-end: 1px solid #e6e9f0; }
  .coverage-table tbody th { position: sticky; inset-block-start: 0; z-index: 2; background: #f5f6fc; }
  .coverage-table td { border: 0; }
  .coverage-table td::before { content: attr(data-label) '：'; display: block; margin-block-end: 7px; font-weight: 600; color: #344054; white-space: normal; }
  .coverage-points { display: inline; margin-inline-start: 8px; }
}
</style>
