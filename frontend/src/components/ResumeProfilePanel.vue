<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import { request, utcTime } from '../api'
import type { Resume, ResumeProfilePreview } from '../types'

const props = defineProps<{ accountId: string; resume: Resume; activeTask?: any }>()
const data = ref<ResumeProfilePreview | null>(null)
const loading = ref(false)
const error = ref('')
const kinds = [
  ['skill', '技能与工具'], ['experience', '工作经历与年月'],
  ['project', '项目与职责'], ['achievement', '成果'],
  ['industry', '行业经历'], ['education', '教育经历'],
  ['certification', '证书资格'], ['preference', '明确偏好'],
]
const groups = computed(() => kinds.map(([kind, title]) => ({
  kind, title, facts: data.value?.profile?.facts.filter(f => f.kind === kind) ?? [],
})).filter(group => group.facts.length))
const states: Record<ResumeProfilePreview['state'], string> = {
  ready: '可用于评分', empty: '尚未生成', historical: '此前生成的资料',
  invalid: '资料校验未通过', unavailable: '资料暂不可用',
}
let controller: AbortController | undefined
async function load() {
  controller?.abort()
  const local = new AbortController()
  const { accountId, resume: { id } } = props
  controller = local
  loading.value = true
  error.value = ''
  try {
    const response = await request<ResumeProfilePreview>(
      `/resumes/${encodeURIComponent(id)}/profile?account_id=${encodeURIComponent(accountId)}`,
      'GET', undefined, local.signal,
    )
    if (response.resume_id !== id || !Object.hasOwn(states, response.state))
      throw new Error('简历资料响应与当前版本不一致，请刷新重试。')
    if (controller === local && !local.signal.aborted && props.accountId === accountId && props.resume.id === id)
      data.value = response
  } catch (e) {
    if (controller === local && !local.signal.aborted) {
      data.value = null
      error.value = e instanceof Error ? e.message : String(e)
    }
  } finally {
    if (controller === local) { loading.value = false; controller = undefined }
  }
}
watch(() => [props.accountId, props.resume.id, props.activeTask?.id,
  props.activeTask?.state, props.activeTask?.details?.progress?.phase], () => {
  data.value = null
  error.value = ''
  void load()
}, { immediate: true })
onUnmounted(() => controller?.abort())
</script>

<template>
  <section class="resume-ai-profile">
    <div class="profile-heading">
      <div>
        <h3>AI精简资料</h3>
        <p>从当前简历中提取的事实与关键词，评分时复用；本人补充的技术与实践另行加入。</p>
      </div>
      <button type="button" class="button secondary" :disabled="loading" @click="load">刷新AI资料</button>
    </div>
    <p class="profile-help">首次有职位需要新评分时自动整理。查看或刷新只读本地资料，不调用AI；当前资料只读，修改原文或补充资料请使用“修改简历”。</p>
    <div v-if="loading" class="profile-loading"><progress aria-label="读取AI精简资料" /> 正在读取已保存资料…</div>
    <p v-if="error" class="feedback error-feedback" role="alert">{{ error }}</p>
    <template v-if="data">
      <p class="profile-state"><span class="pill" :class="data.state === 'ready' ? 'green' : 'amber'">{{ states[data.state] }}</span></p>
      <p v-if="data.reason" class="profile-help">{{ data.reason }}</p>
      <template v-if="data.profile">
        <dl class="profile-meta">
          <div><dt>对应简历</dt><dd>{{ resume.title }}</dd></div>
          <div><dt>资料保存时间</dt><dd>{{ utcTime(data.profile.created_at) }}</dd></div>
          <div><dt>内容规模</dt><dd>原文 {{ data.profile.source_chars }} 字 · 结构化资料 {{ data.profile.profile_chars }} 字符 · {{ data.profile.facts.length }} 条事实</dd></div>
          <div><dt>本次资料记录的Token</dt><dd>输入 {{ data.profile.input_tokens ?? '未记录' }} · 输出 {{ data.profile.output_tokens ?? '未记录' }}</dd></div>
        </dl>
        <p class="profile-help">字符数不是Token。资料可能沿用既有缓存；未记录用量不代表零费用，也不是本轮评分费用。</p>
        <div v-for="group in groups" :key="group.kind" class="profile-group" :data-kind="group.kind">
          <h4>{{ group.title }} <small>{{ group.facts.length }} 条</small></h4>
          <ul class="profile-facts" role="list">
            <li v-for="(fact, index) in group.facts" :key="index">
              <p v-if="fact.keywords.length" class="profile-keywords"><span v-for="keyword in fact.keywords" :key="keyword">{{ keyword }}</span></p>
              <p class="profile-evidence">{{ fact.evidence }}</p>
            </li>
          </ul>
        </div>
      </template>
    </template>
  </section>
</template>

<style scoped>
.resume-ai-profile { margin-block: 24px; padding: 20px; border: 1px solid #d9def1; border-radius: 12px; background: #f8faff; min-inline-size: 0; overflow-wrap: anywhere; }
.profile-heading { display: flex; align-items: start; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
.profile-heading h3 { margin: 0 0 8px; font-size: 1rem; }
.profile-heading p, .profile-help { font-size: .8rem; color: #535d70; line-height: 1.8; }
.profile-heading p { margin: 0; }
.profile-help { margin-block: 12px; }
.profile-loading { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; font-size: .8rem; }
.profile-state { margin-block: 16px; }
.profile-meta { display: grid; gap: 10px; margin-block: 16px; font-size: .8rem; }
.profile-meta div { display: grid; grid-template-columns: minmax(0, 135px) minmax(0, 1fr); gap: 12px; }
.profile-meta dt { color: #535d70; }
.profile-meta dd { margin: 0; }
.profile-group { margin-block-start: 24px; }
.profile-group h4 { margin: 0 0 12px; font-size: .9rem; }
.profile-group small { margin-inline-start: 8px; font-weight: 400; color: #535d70; }
.profile-facts { display: grid; gap: 10px; padding: 0; list-style: none; }
.profile-facts li { min-inline-size: 0; padding: 14px; border: 1px solid #e1e5f0; border-radius: 8px; background: white; }
.profile-keywords { display: flex; flex-wrap: wrap; gap: 6px; margin: 0 0 8px; }
.profile-keywords span { padding: 2px 7px; background: #eef0fa; border-radius: 4px; color: #464299; font-size: .75rem; }
.profile-evidence { margin: 0; white-space: pre-wrap; font-size: .85rem; line-height: 1.85; }
@media (max-width: 600px) { .resume-ai-profile { padding: 14px; } .profile-meta div { grid-template-columns: 1fr; gap: 4px; } }
</style>
