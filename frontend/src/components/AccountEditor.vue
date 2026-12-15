<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import {
  PlusOutlined,
  CloseOutlined,
} from '@ant-design/icons-vue'
import type { AccountDraft } from '../composables/useWorkspace'
import AiFields from './AiFields.vue'
import RulesFields from './RulesFields.vue'
import CityPicker from './CityPicker.vue'
import { findSalaryBand, salaryName, salaryOptions } from '../data/bossSalary'
defineEmits<{ save: [] }>()
defineProps<{ desktop?: boolean }>()
const draft = defineModel<AccountDraft>({ required: true })
const currentSalaryBand = computed(() => findSalaryBand(draft.value.config))
const selectedSalaryKey = computed(() => currentSalaryBand.value?.key ?? 'saved-range')
const keyword = ref(''),
  keywordError = ref('')
watch(
  () => draft.value,
  () => {
    keyword.value = ''
    keywordError.value = ''
  },
  { immediate: true },
)
function addKeyword() {
  const value = keyword.value.trim()
  if (!value) {
    keywordError.value = '请先输入关键词。'
    return
  }
  if (draft.value.config.keywords.length >= 20) {
    keywordError.value = '最多保存 20 个关键词。'
    return
  }
  if (!draft.value.config.keywords.includes(value))
    draft.value.config.keywords.push(value)
  keyword.value = ''
  keywordError.value = ''
}
function keywordEnter(event: KeyboardEvent) {
  if (!event.isComposing) {
    event.preventDefault()
    addKeyword()
  }
}
function selectSalary(event: Event) {
  const band = salaryOptions.find(option => option.key === (event.target as HTMLSelectElement).value)
  if (!band) return
  draft.value.config.salary_min_yuan = band.min_yuan
  draft.value.config.salary_max_yuan = band.max_yuan
}
</script>

<template>
  <form
    id="account-config-form"
    class="editor-form account-editor"
    :action="draft.id ? `/api/accounts/${draft.id}` : '/api/accounts'"
    method="post"
    aria-label="Boss 账户配置表单"
    @submit.prevent="$emit('save')"
  >
    <p class="editor-intro">每个账户独立保存搜索偏好、浏览预算与匹配规则。保存后在下一次开启任务时生效。</p>
    <div class="panel-body">
      <fieldset class="config-section">
        <legend><span class="section-number">01</span>搜索与账户设置</legend>
        <div class="field-grid">
          <div class="field">
            <label for="account-name"
              >账户名称 <span class="required">*</span></label
            ><input
              id="account-name"
              v-model="draft.name"
              name="name"
              required
              maxlength="100"
              placeholder="例如：我的 Boss 主账号"
              autocomplete="off"
              autofocus
            />
          </div>
          <CityPicker
            class="full"
            v-model="draft.config.city_code"
            :key="draft.id ?? 'new'"
          />
          <div class="field full">
            <label for="boss-keyword"
              >职位搜索关键词 <span class="required">*</span></label
            ><span id="keywords-help" class="field-hint"
              >按顺序搜索，可添加多个求职方向，最多 20 个。</span
            >
            <div class="inline-field">
              <input
                id="boss-keyword"
                v-model="keyword"
                name="keyword_draft"
                maxlength="100"
                placeholder="输入职位，如 Rust 开发工程师"
                aria-describedby="keywords-help"
                @keydown.enter="keywordEnter"
                @input="keywordError = ''"
              /><button
                type="button"
                class="button secondary"
                @click="addKeyword"
              >
                <PlusOutlined aria-hidden="true" />添加
              </button>
            </div>
            <p v-if="keywordError" class="field-error" role="status">
              {{ keywordError }}
            </p>
            <div class="keyword-list">
              <span
                v-for="(word, i) in draft.config.keywords"
                :key="word"
                class="keyword-tag"
                >{{ word
                }}<button
                  type="button"
                  :aria-label="`移除关键词 ${word}`"
                  @click="draft.config.keywords.splice(i, 1)"
                >
                  <CloseOutlined aria-hidden="true" /></button></span
              ><span v-if="!draft.config.keywords.length" class="field-hint"
                >尚未添加搜索关键词。</span
              >
            </div>
          </div>
        </div>
      </fieldset>
      <fieldset class="config-section salary-config">
        <legend><span class="section-number">02</span>薪资待遇</legend>
        <div class="field-grid">
          <div class="field full">
            <label for="boss-salary">期望薪资待遇</label>
            <select
              id="boss-salary"
              :value="selectedSalaryKey"
              name="salary_band"
              aria-describedby="boss-salary-help"
              @change="selectSalary"
            >
              <optgroup v-if="!currentSalaryBand" label="已保存（保留原值）">
                <option value="saved-range">{{ salaryName(draft.config) }}</option>
              </optgroup>
              <option v-for="band in salaryOptions" :key="band.key" :value="band.key">
                {{ band.name }}
              </option>
            </select>
          </div>
        </div>
        <p id="boss-salary-help" class="note">
          与Boss薪资选项一致，单选后点击保存配置，下次任务生效。按所选档位搜索，采集后仍按月薪区间交集复核；K为千元，·14薪不折算。选择“不限”关闭薪资过滤；启用时，面议或无法确认的月薪不参与评分和候选。
          <template v-if="!currentSalaryBand">原自定义范围已保留；重新选择档位并保存后才会替换。</template>
        </p>
      </fieldset>
      <fieldset class="config-section">
        <legend>
          <span class="section-number">03</span>采集节奏与单轮预算
        </legend>
        <div class="field-grid">
          <div class="field">
            <label for="boss-max-jobs">单轮最多处理职位</label>
            <div class="input-unit">
              <input
                id="boss-max-jobs"
                v-model.number="draft.config.max_jobs"
                name="max_jobs"
                type="number"
                min="1"
                max="500"
                required
                aria-describedby="boss-max-jobs-help"
              /><span>个</span>
            </div>
            <p id="boss-max-jobs-help" class="field-hint">所有关键词共用此上限，按不同职位 ID 计数，含过滤或失败的职位。保存后下次开启任务生效；历史职位不会自动清空。</p>
          </div>
          <div class="field">
            <label for="boss-max-scrolls">每个关键词最多滚动</label>
            <div class="input-unit">
              <input
                id="boss-max-scrolls"
                v-model.number="draft.config.max_scrolls"
                name="max_scrolls"
                type="number"
                min="1"
                max="30"
                required
              /><span>次</span>
            </div>
          </div>
          <div class="field">
            <label for="boss-delay-min">最小访问间隔</label>
            <div class="input-unit">
              <input
                id="boss-delay-min"
                v-model.number="draft.config.delay_min_seconds"
                name="delay_min_seconds"
                type="number"
                min="5"
                max="120"
                required
              /><span>秒</span>
            </div>
          </div>
          <div class="field">
            <label for="boss-delay-max">最大访问间隔</label>
            <div class="input-unit">
              <input
                id="boss-delay-max"
                v-model.number="draft.config.delay_max_seconds"
                name="delay_max_seconds"
                type="number"
                min="5"
                max="120"
                required
              /><span>秒</span>
            </div>
          </div>
          <div class="field">
            <label for="boss-run-minutes">单轮最长运行时间</label>
            <div class="input-unit">
              <input
                id="boss-run-minutes"
                v-model.number="draft.config.max_run_minutes"
                name="max_run_minutes"
                type="number"
                min="1"
                max="120"
                required
              /><span>分钟</span>
            </div>
          </div>
          <div class="field">
            <label for="boss-daily-limit">每日投递上限</label>
            <div class="input-unit">
              <input
                id="boss-daily-limit"
                v-model.number="draft.config.daily_delivery_limit"
                name="daily_delivery_limit"
                type="number"
                min="1"
                max="1000"
                required
              /><span>份</span>
            </div>
            <span class="field-hint"
              >同账户多轮任务共用北京时间当日额度，预占与待核验也计入；上限不是投递目标。</span
            >
          </div>
        </div>
        <p class="note">
          每次访问在设定区间内随机等待；遇到登录失效或安全验证会停止本轮。
          达到预算后结束，不为凑满额度反复搜索。访问间隔不能保证避免平台限制。
        </p>
      </fieldset>
      <fieldset class="config-section">
        <legend><span class="section-number">04</span>账户独立匹配策略</legend>
        <div class="override-option">
          <div>
            <strong>独立 AI 连接</strong>
            <p>为当前账户选择其他模型；关闭时使用全局 AI 配置。</p>
          </div>
          <label class="switch-control"
            ><input
              id="account-own-ai"
              v-model="draft.ownAi"
              name="own_ai"
              type="checkbox"
            /><span aria-hidden="true" class="switch-track"></span
            ><span>单独配置 AI</span></label
          >
        </div>
        <div v-if="draft.ownAi" class="override-fields">
          <AiFields v-model="draft.ai" prefix="account-ai" :desktop="desktop" />
        </div>
        <div class="override-option">
          <div>
            <strong>独立评分规则</strong>
            <p>单独设置权重、筛选门槛与有效期；关闭时继承全局规则。</p>
          </div>
          <label class="switch-control"
            ><input
              id="account-own-rules"
              v-model="draft.ownRules"
              name="own_rules"
              type="checkbox"
            /><span aria-hidden="true" class="switch-track"></span
            ><span>单独配置评分</span></label
          >
        </div>
        <div v-if="draft.ownRules" class="override-fields">
          <RulesFields v-model="draft.rules" prefix="account-rules" />
        </div>
      </fieldset>
    </div>
  </form>
</template>
