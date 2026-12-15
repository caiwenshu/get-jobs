<script setup lang="ts">
import CoreSkillCoverage from './CoreSkillCoverage.vue'
import ResumeSupplement from './ResumeSupplement.vue'
import {
  AuditOutlined,
  CheckCircleOutlined,
  HistoryOutlined,
  ReloadOutlined,
  SaveOutlined,
} from '@ant-design/icons-vue'
import { Tabs as ATabs } from 'ant-design-vue'
import { utcTime } from '../api'
import { dimensionLabels } from '../types'
import {
  useScoreAudit,
  type ScoreAuditProps,
} from '../composables/useScoreAudit'
const props = defineProps<ScoreAuditProps>()
const emit = defineEmits<{ changed: [] }>()
const ATabPane = ATabs.TabPane
const {
  tab,
  detailTab,
  loading,
  saving,
  detailLoading,
  error,
  notice,
  rows,
  total,
  page,
  query,
  outcome,
  reviewState,
  selected,
  promptData,
  promptTitle,
  promptContent,
  review,
  statusLabels,
  reviewLabels,
  audit,
  call,
  assessment,
  profile,
  pretty,
  shortHash,
  loadRows,
  open,
  saveReview,
  savePrompt,
  activate,
  editFromAudit,
  applyFilter,
  contribution,
  changePage,
  closeDetail,
  loadDefaultPrompt,
  editVersion,
} = useScoreAudit(props, () => emit('changed'))
const constraintLabels: Record<string, string> = {
  pass: '满足',
  fail: '明确不符',
  unknown: '待确认',
}
const recommendationLabels: Record<string, string> = {
  eligible_preview: '高匹配候选',
  below_threshold: '低于门槛',
  blocked: '不满足硬性条件',
  review: '需要人工确认',
}
</script>

<template>
  <section class="score-audit-page" aria-label="评分审计">
    <div v-if="error" role="alert" class="audit-notice error">{{ error }}</div>
    <div v-if="notice" role="status" class="audit-notice success">
      {{ notice }}
    </div>
    <a-tabs v-model:active-key="tab">
      <a-tab-pane key="records" tab="逐条审计">
        <div class="panel audit-panel">
          <div class="audit-heading">
            <div>
              <h2><AuditOutlined aria-hidden="true" /> 每个分数，都有来处</h2>
              <p>
                核对输入、证据与模型判断，标记人工核查进度。评分标准通过提示词版本调整。
              </p>
            </div>
            <button class="button quiet" :disabled="loading" @click="loadRows">
              <ReloadOutlined aria-hidden="true" /> 刷新记录
            </button>
          </div>
          <form class="audit-filters" @submit.prevent="applyFilter">
            <label
              >职位或公司<input
                v-model="query"
                maxlength="200"
                placeholder="搜索历史评分"
            /></label>
            <label
              >执行结果<select v-model="outcome" @change="applyFilter">
                <option value="">全部结果</option>
                <option value="success">已评分</option>
                <option value="failed">失败</option>
                <option value="running">执行中</option>
                <option value="cancelled">已停止</option>
              </select></label
            >
            <label
              >人工核查<select v-model="reviewState" @change="applyFilter">
                <option value="">全部核查状态</option>
                <option value="pending">未核查</option>
                <option value="checked">已核查</option>
              </select></label
            >
            <button class="button primary" type="submit" :disabled="loading">
              查询
            </button>
          </form>
          <p v-if="loading || detailLoading" role="status">正在读取审计记录…</p>
          <div class="table-scroll">
            <table class="audit-table">
              <thead>
                <tr>
                  <th>职位与公司</th>
                  <th>结果 / 分数</th>
                  <th>提示词 / 模型</th>
                  <th>人工核查</th>
                  <th>时间</th>
                  <th>操作</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="row in rows" :key="row.source_key">
                  <td>
                    <strong>{{ row.job_title }}</strong
                    ><small>{{ row.company || '公司信息未记录' }}</small>
                  </td>
                  <td>
                    <span :class="['audit-outcome', row.outcome]">{{
                      statusLabels[row.outcome]
                    }}</span
                    ><strong v-if="row.score !== null" class="audit-score">{{
                      row.score
                    }}</strong>
                  </td>
                  <td>
                    <span>{{ row.prompt_name || '历史版本未记录' }}</span
                    ><small>{{
                      row.model || (row.legacy ? '历史记录' : '等待模型')
                    }}</small>
                  </td>
                  <td>
                    {{ reviewLabels[row.review_state] }}
                  </td>
                  <td>{{ utcTime(row.created_at) }}</td>
                  <td>
                    <button
                      class="button quiet"
                      :disabled="detailLoading || loading"
                      @click="open(row.source_key)"
                    >
                      审计评分
                    </button>
                  </td>
                </tr>
                <tr v-if="!loading && !rows.length">
                  <td colspan="6" class="audit-empty">
                    暂无符合条件的评分记录。完成评分后可在这里逐条核对。
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <div class="audit-pagination">
            <span>共 {{ total }} 条 · 每页 20 条</span>
            <div>
              <button
                class="button quiet"
                :disabled="page <= 1 || loading"
                @click="changePage(-1)"
              >
                上一页</button
              ><span>第 {{ page }} 页</span
              ><button
                class="button quiet"
                :disabled="page * 20 >= total || loading"
                @click="changePage(1)"
              >
                下一页
              </button>
            </div>
          </div>
        </div>
      </a-tab-pane>
      <a-tab-pane key="prompts" tab="提示词版本">
        <div v-if="promptData" class="audit-prompt-layout">
          <section class="panel audit-panel">
            <div class="audit-heading">
              <div>
                <h2>
                  <SaveOutlined aria-hidden="true" /> 调整判断方式，保留每个版本
                </h2>
                <p>
                  当前账户使用：{{ promptData.active.title }} ·
                  {{ shortHash(promptData.active.content_hash) }}
                </p>
              </div>
            </div>
            <p class="audit-help">
              保存并启用只影响新任务。内容改变后，该账户后续评分使用新的缓存身份；历史评分仍可审计。证据引用协议与
              Rust 计分校验固定保留。
            </p>
            <p class="audit-help">优化核心技能判断时，可根据逐项审计调整技能提取粒度、备选关系与满足标准；不能直接指定覆盖百分比。覆盖率固定按满足 1、部分满足 0.5、未找到证据 0 等权计算。</p>
            <form class="audit-prompt-form" @submit.prevent="savePrompt">
              <label for="audit-prompt-title">新版本名称</label
              ><input
                id="audit-prompt-title"
                v-model="promptTitle"
                :disabled="saving"
                maxlength="120"
                required
                placeholder="例如：更重视实际项目职责"
              />
              <label for="audit-prompt-content">评分规则提示词</label
              ><textarea
                id="audit-prompt-content"
                v-model="promptContent"
                :disabled="saving"
                rows="20"
                maxlength="20000"
                required
              ></textarea>
              <div class="audit-form-footer">
                <span>{{ promptContent.length }} / 20000 字 · 至少50字</span
                ><button
                  type="button"
                  class="button quiet"
                  :disabled="saving"
                  @click="loadDefaultPrompt"
                >
                  载入默认文本</button
                ><button
                  type="submit"
                  class="button primary"
                  :disabled="
                    saving ||
                    promptContent.trim().length < 50 ||
                    !promptTitle.trim()
                  "
                >
                  <SaveOutlined aria-hidden="true" /> 保存并启用新版本
                </button>
              </div>
            </form>
          </section>
          <section class="panel audit-panel">
            <h2><HistoryOutlined aria-hidden="true" /> 版本历史</h2>
            <p>正文不可覆盖修改。启用旧版本可恢复该版本的判断方式。</p>
            <div v-if="!promptData.versions.length" class="audit-empty">
              当前使用内置或部署文件提示词。保存后开始记录页面版本。
            </div>
            <article
              v-for="version in promptData.versions"
              :key="version.id"
              class="audit-version"
            >
              <strong>{{ version.title }}</strong
              ><small
                >{{ utcTime(version.created_at) }} ·
                {{ shortHash(version.content_hash) }}</small
              >
              <div class="audit-version-actions">
                <span v-if="version.active_key" class="audit-outcome success"
                  >当前启用</span
                ><button
                  class="button quiet"
                  :disabled="saving"
                  @click="editVersion(version)"
                >
                  以此编辑</button
                ><button
                  v-if="!version.active_key"
                  class="button quiet"
                  :disabled="saving"
                  @click="activate(version)"
                >
                  启用此版本
                </button>
              </div>
              <details>
                <summary>查看版本正文</summary>
                <pre>{{ version.content }}</pre>
              </details>
            </article>
          </section>
        </div>
      </a-tab-pane>
    </a-tabs>
    <a-drawer
      :open="!!selected && active"
      title="逐职位评分审计"
      width="min(100vw, 1000px)"
      :z-index="1300"
      root-class-name="score-audit-drawer"
      @close="closeDetail"
    >
      <template v-if="audit">
        <div v-if="error" role="alert" class="audit-notice error">
          {{ error }}
        </div>
        <div v-if="notice" role="status" class="audit-notice success">
          {{ notice }}
        </div>
        <div class="audit-detail-heading">
          <span class="audit-outcome" :class="audit.outcome">{{
            statusLabels[audit.outcome]
          }}</span>
          <h2>{{ audit.job_snapshot.title || '历史职位' }}</h2>
          <p>
            {{ audit.job_snapshot.company || '' }} ·
            {{ utcTime(audit.created_at) }}
          </p>
          <strong v-if="audit.score !== null" class="audit-detail-score"
            >{{ audit.score }} <small>自动匹配分</small></strong
          >
        </div>
        <p v-if="assessment" class="audit-help">
          核心技能覆盖率 {{ assessment.core_skill_coverage }}% ·
          {{
            recommendationLabels[audit.result_json.recommendation] ||
            audit.result_json.recommendation
          }}
        </p>
        <p v-if="selected.historical_io_missing" class="audit-notice">
          这条历史记录未保存原始 AI
          请求、返回或提示词快照，无法还原的部分标为未记录。
        </p>
        <p v-if="audit.error_message" class="audit-notice error">
          {{ audit.error_code || '评分未通过' }}：{{ audit.error_message }}
        </p>
        <a-tabs v-model:active-key="detailTab">
          <a-tab-pane key="result" tab="评分与依据">
            <CoreSkillCoverage v-if="assessment" :result="audit.result_json" />
            <div v-if="assessment" class="audit-dimensions">
              <article
                v-for="dimension in assessment.dimensions"
                :key="dimension.name"
                class="audit-evidence-card"
              >
                <h3>
                  {{ dimensionLabels[dimension.name] || dimension.name }}
                  <span>{{
                    dimension.applicable ? `${dimension.rating} / 4` : '不适用'
                  }}</span>
                </h3>
                <p>{{ dimension.reason }}</p>
                <p class="audit-help">
                  Rust计分：{{ contribution(dimension.name) }}
                </p>
                <div class="audit-quotes">
                  <section>
                    <small>JD 原文证据</small>
                    <blockquote>
                      {{ dimension.jd_evidence || '未引用' }}
                    </blockquote>
                  </section>
                  <section>
                    <small>简历原文证据</small>
                    <blockquote>
                      {{ dimension.resume_evidence || '未引用' }}
                    </blockquote>
                  </section>
                </div>
              </article>
              <article
                v-if="assessment.required_years !== null"
                class="audit-evidence-card"
              >
                <h3>年限核对</h3>
                <p>
                  JD最低
                  {{ assessment.required_years }} 年，Rust合并重叠期间后为
                  {{ audit.result_json.related_months ?? '未记录' }} 个月。
                </p>
                <div
                  v-for="(period, i) in assessment.relevant_periods"
                  :key="i"
                >
                  <strong
                    >{{ period.start }} ～
                    {{ period.end === 'present' ? '至今' : period.end }}</strong
                  >
                  <blockquote>{{ period.resume_evidence }}</blockquote>
                </div>
              </article>
              <article
                v-if="assessment.hard_constraints?.length"
                class="audit-evidence-card"
              >
                <h3>硬性条件</h3>
                <div v-for="(item, i) in assessment.hard_constraints" :key="i">
                  <strong
                    >{{ item.name }} ·
                    {{ constraintLabels[item.status] || item.status }}</strong
                  >
                  <blockquote>{{ item.jd_evidence }}</blockquote>
                  <blockquote>
                    {{ item.resume_evidence || '简历未提供依据' }}
                  </blockquote>
                </div>
              </article>
              <article
                v-if="assessment.gaps?.length"
                class="audit-evidence-card"
              >
                <h3>差距与待确认项</h3>
                <ul>
                  <li v-for="(gap, i) in assessment.gaps" :key="i">
                    {{ gap }}
                  </li>
                </ul>
              </article>
              <article class="audit-evidence-card">
                <h3>问候草稿 · 未发送</h3>
                <p>{{ assessment.greeting }}</p>
              </article>
            </div>
            <p v-else class="audit-empty">
              尚无通过校验的评分结果。可在“原始交互”中核对返回与失败原因。
            </p>
          </a-tab-pane>
          <a-tab-pane key="input" tab="当时输入"
            ><h3>职位原文</h3>
            <p v-if="audit.job_snapshot.snapshot_missing" class="audit-notice">
              旧失败记录未保存当时 JD，当前名称仅用于定位。
            </p>
            <pre class="audit-pre">{{
              audit.job_snapshot.description || '当时 JD 未记录'
            }}</pre>
            <h3>实际发送的简历证据池</h3>
            <ol v-if="profile?.evidence" class="audit-source-list" start="0">
              <li v-for="(text, i) in profile.evidence" :key="i">{{ text }}</li>
            </ol>
            <p v-else>未记录</p>
            <details v-if="selected.resume">
              <summary>查看当时版本的完整简历</summary>
              <pre class="audit-pre">{{ selected.resume.content }}</pre>
            </details>
            <ResumeSupplement v-if="selected?.resume" :resume="selected.resume" />
            <h3>计分规则快照</h3>
            <pre class="audit-pre">{{ pretty(call?.rules_json) }}</pre>
          </a-tab-pane>
          <a-tab-pane key="raw" tab="原始交互"
            ><div v-if="call" class="audit-call-meta">
              <span>模型：{{ call.model }}</span
              ><span>调用：{{ call.id }}</span
              ><span
                >批次：{{ call.batch_no }} ·
                {{ call.elapsed_ms ?? '未完成' }} ms</span
              ><span
                >输入 / 输出 Token：{{ call.input_tokens ?? '未回报' }} /
                {{ call.output_tokens ?? '未回报' }}</span
              >
            </div>
            <h3>实际请求 JSON</h3>
            <pre class="audit-pre">{{ pretty(call?.request_json) }}</pre>
            <h3>接口返回 JSON（密钥及思考字段已剔除）</h3>
            <pre class="audit-pre">{{ pretty(call?.response_json) }}</pre>
            <p v-if="call?.error_message" class="audit-notice error">
              {{ call.error_message }}
            </p></a-tab-pane
          >
          <a-tab-pane key="prompt" tab="提示词快照"
            ><template v-if="call"
              ><h3>{{ call.prompt_name }}</h3>
              <p>规则指纹：{{ call.prompt_hash }}</p>
              <pre class="audit-pre">{{ call.prompt_content }}</pre>
              <button class="button quiet" @click="editFromAudit">
                以这次规则编辑新版本
              </button>
              <details>
                <summary>查看实际系统消息（含固定协议）</summary>
                <pre class="audit-pre">{{
                  call.request_json.messages
                    ?.filter((m: any) => m.role === 'system')
                    .map((m: any) => m.content)
                    .join('\n\n')
                }}</pre>
              </details></template
            >
            <p v-else>历史提示词正文未记录。</p></a-tab-pane
          >
        </a-tabs>
        <form
          class="audit-review-form"
          :action="
            audit
              ? '/api/score-audits/' +
                encodeURIComponent(audit.source_key) +
                '/review'
              : undefined
          "
          method="post"
          aria-labelledby="audit-review-heading"
          @submit.prevent="saveReview"
        >
          <h3 id="audit-review-heading">
            <CheckCircleOutlined aria-hidden="true" /> 人工核查
          </h3>
          <div class="audit-reviewed-control">
            <input
              id="audit-reviewed"
              v-model="review.reviewed"
              type="checkbox"
              name="reviewed"
              :disabled="saving"
              aria-describedby="audit-review-help"
            />
            <label for="audit-reviewed">已人工核查</label>
          </div>
          <p id="audit-review-help">
            仅记录是否已核对，不改变 AI
            分数或后续评分。需要调整评分标准时，请在“提示词版本”保存新版本。
          </p>
          <button class="button primary" type="submit" :disabled="saving">
            <SaveOutlined aria-hidden="true" /> 保存核查标记
          </button>
        </form>
      </template>
    </a-drawer>
  </section>
</template>

<style>
.audit-panel {
  padding: 24px;
}
.audit-heading {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 20px;
}
.audit-heading h2,
.audit-panel > h2 {
  font-size: 18px;
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0 0 8px;
}
.audit-heading p,
.audit-panel > p,
.audit-help {
  color: var(--muted, #67748a);
  line-height: 1.7;
  margin: 0;
}
.audit-filters {
  display: grid;
  grid-template-columns: minmax(180px, 1fr) 150px 160px auto;
  align-items: end;
  gap: 14px;
  margin-bottom: 18px;
}
.audit-filters label,
.audit-prompt-form > label,
.audit-review-form > label,
.audit-review-fields label {
  display: flex;
  flex-direction: column;
  gap: 8px;
  color: #526078;
  font-size: 13px;
  font-weight: 600;
}
.score-audit-page input,
.score-audit-page select,
.score-audit-page textarea,
.audit-review-form select,
.audit-review-form textarea {
  border: 1px solid #dce3ef;
  border-radius: 9px;
  background: white;
  padding: 10px 12px;
  color: #26334b;
  font: inherit;
  min-width: 0;
}
.audit-filters input,
.audit-filters select,
.audit-review-form textarea {
  width: 100%;
}
.audit-table {
  width: 100%;
  border-collapse: collapse;
  min-width: 790px;
  text-align: left;
}
.audit-table th {
  font-size: 12px;
  color: #718096;
  background: #f8faff;
  font-weight: 600;
}
.audit-table td,
.audit-table th {
  padding: 15px 12px;
  border-bottom: 1px solid #edf0f6;
}
.audit-table td {
  font-size: 13px;
}
.audit-table small,
.audit-version > small {
  display: block;
  color: #7a8799;
  margin-top: 6px;
  font-size: 12px;
}
.audit-table td > strong {
  display: block;
  max-width: 260px;
}
.audit-score {
  font-size: 23px;
  margin-top: 5px;
  color: #365cc9;
}
.audit-outcome {
  display: inline-block;
  padding: 4px 9px;
  border-radius: 6px;
  background: #f0f3f9;
  color: #68768c;
  font-size: 12px;
}
.audit-outcome.success {
  background: #edf9f3;
  color: #27815c;
}
.audit-outcome.failed {
  background: #fff1ef;
  color: #bc4949;
}
.audit-outcome.running {
  background: #edf2ff;
  color: #4967ca;
}
.audit-pagination {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 20px;
  color: #718096;
  font-size: 13px;
  gap: 12px;
}
.audit-pagination > div {
  display: flex;
  align-items: center;
  gap: 12px;
}
.audit-empty {
  padding: 28px !important;
  text-align: center;
  color: #7a8799;
  line-height: 1.8;
}
.audit-notice {
  padding: 12px 15px;
  background: #f3f6ff;
  border: 1px solid #dde5f8;
  color: #556789;
  border-radius: 9px;
  margin-bottom: 16px;
  overflow-wrap: anywhere;
}
.audit-notice.error {
  background: #fff3f1;
  border-color: #f4d8d3;
  color: #a94442;
}
.audit-notice.success {
  background: #eef9f3;
  color: #347c5d;
  border-color: #d8ecdf;
}
.audit-prompt-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.5fr) minmax(260px, 1fr);
  gap: 22px;
}
.audit-prompt-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
  margin-top: 20px;
}
.audit-prompt-form textarea {
  resize: vertical;
  line-height: 1.8;
  min-height: 350px;
}
.audit-form-footer {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
.audit-form-footer > span {
  font-size: 12px;
  color: #78849a;
  margin-right: auto;
}
.audit-version {
  padding: 18px 0;
  border-bottom: 1px solid #e9edf5;
}
.audit-version-actions {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  margin: 12px 0;
}
.score-audit-page details > summary,
.score-audit-drawer details > summary {
  cursor: pointer;
  color: #4669bd;
  font-size: 13px;
  padding: 12px 0;
}
.score-audit-page details pre,
.audit-pre {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  background: #f6f8fc;
  padding: 16px;
  border: 1px solid #e7edf5;
  border-radius: 9px;
  font-size: 12px;
  line-height: 1.9;
  max-height: 520px;
  overflow: auto;
}
.score-audit-drawer .ant-drawer-content-wrapper {
  max-width: 100vw;
}
.audit-detail-heading {
  position: relative;
  padding-right: 100px;
  margin-bottom: 20px;
}
.audit-detail-heading h2 {
  font-size: 22px;
  margin: 12px 0 8px;
  overflow-wrap: anywhere;
}
.audit-detail-heading p {
  color: #778399;
}
.audit-detail-score {
  position: absolute;
  right: 0;
  top: 12px;
  font-size: 38px;
  color: #4163d3;
}
.audit-detail-score small {
  display: block;
  font-size: 12px;
  color: #78869c;
  font-weight: 400;
}
.audit-dimensions {
  display: grid;
  gap: 14px;
}
.audit-evidence-card {
  border: 1px solid #e3e9f3;
  border-radius: 10px;
  padding: 18px;
}
.audit-evidence-card h3 {
  font-size: 15px;
  display: flex;
  justify-content: space-between;
  gap: 12px;
}
.audit-evidence-card h3 span {
  color: #6680b3;
}
.audit-evidence-card p,
.audit-evidence-card li {
  line-height: 1.8;
  color: #64718a;
}
.audit-quotes {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 16px;
}
.audit-quotes small {
  color: #8290a6;
}
.audit-evidence-card blockquote {
  margin: 8px 0 0;
  padding: 10px 12px;
  background: #f6f8fc;
  border-left: 3px solid #c7d7ff;
  line-height: 1.8;
  font-size: 13px;
  color: #53627b;
}
.audit-source-list {
  padding-left: 30px;
}
.audit-source-list li {
  line-height: 1.9;
  margin-bottom: 8px;
  white-space: pre-wrap;
}
.audit-call-meta {
  display: grid;
  gap: 8px;
  font-size: 12px;
  color: #6d7c94;
  overflow-wrap: anywhere;
  margin-bottom: 20px;
}
.audit-review-form {
  margin-top: 26px;
  padding-top: 20px;
  border-top: 1px solid #e5eaf4;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.audit-review-form h3 {
  display: flex;
  gap: 8px;
  align-items: center;
  font-size: 16px;
}
.audit-reviewed-control {
  display: flex;
  align-items: center;
  gap: 10px;
}
.audit-reviewed-control label {
  display: inline-flex;
  align-items: center;
  min-block-size: 48px;
  padding-inline: 4px;
  cursor: pointer;
}
.audit-reviewed-control input {
  accent-color: var(--primary);
  inline-size: 1.25em;
  block-size: 1.25em;
  min-block-size: 1.25em;
  padding: 0;
  cursor: pointer;
}
.audit-reviewed-control input:disabled + label {
  opacity: 0.6;
  cursor: not-allowed;
}
.audit-review-form p {
  font-size: 12px;
  color: #53627b;
}
.audit-review-form > button {
  align-self: flex-end;
}
@media (max-width: 1000px) {
  .audit-prompt-layout {
    grid-template-columns: 1fr;
  }
  .audit-filters {
    grid-template-columns: 1fr 1fr;
  }
  .audit-heading {
    flex-wrap: wrap;
  }
}
@media (max-width: 600px) {
  .audit-panel {
    padding: 17px;
  }
  .audit-filters {
    grid-template-columns: 1fr;
  }
  .audit-filters button {
    width: 100%;
  }
  .audit-pagination {
    flex-wrap: wrap;
  }
  .audit-quotes {
    grid-template-columns: 1fr;
  }
  .audit-form-footer button {
    width: 100%;
  }
  .audit-detail-heading {
    padding-right: 0;
  }
  .audit-detail-score {
    position: static;
    display: block;
    margin-top: 14px;
  }
  .score-audit-drawer .ant-drawer-body {
    padding: 18px;
  }
}
</style>
