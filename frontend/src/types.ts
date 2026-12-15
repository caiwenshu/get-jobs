export interface AiConfig {
  id?: string | null
  has_api_key?: boolean
  api_key?: string
  base_url: string
  model: string
  api_key_env: string
  batch_size: number
  timeout_seconds: number
  prompt_version: string
}
export interface Rules {
  weights: number[]
  threshold: number
  minimum_core_coverage: number
  validity_months: number
  redelivery_months: number
}
export interface BossConfig {
  keywords: string[]
  city_code: string
  salary_min_yuan: number | null
  salary_max_yuan: number | null
  max_jobs: number
  max_scrolls: number
  delay_min_seconds: number
  delay_max_seconds: number
  max_run_minutes: number
  daily_delivery_limit: number
  ai_override: AiConfig | null
  rules_override: Rules | null
}
export interface Account {
  id: string
  name: string
  config: BossConfig
}
export interface Resume {
  id: string
  account_id: string
  title: string
  content: string
  technical_skills?: string
  skill_practices?: string
  created_at: string
}
export interface ResumeProfilePreview {
  resume_id: string
  state: 'ready' | 'empty' | 'historical' | 'invalid' | 'unavailable'
  reason: string | null
  profile: {
    id: string
    created_at: string
    source_chars: number
    profile_chars: number
    input_tokens: number | null
    output_tokens: number | null
    facts: { kind: string; keywords: string[]; evidence: string }[]
  } | null
}
export type Page =
  'workbench' | 'jobs' | 'account' | 'resume' | 'ai' | 'blacklist' | 'audit' | 'delivery'
export const dimensionLabels: Record<string, string> = {
  skills: '工作技能',
  responsibilities: '职责与项目',
  experience: '相关年限',
  industry: '行业背景',
  education: '学历资格',
}
export const dimensions = [
  {
    key: 'skills',
    title: '工作技能',
    help: '核心技能、技术栈与工具的覆盖程度',
  },
  {
    key: 'responsibilities',
    title: '职责与项目',
    help: '实际工作内容和项目经历的相关性',
  },
  {
    key: 'experience',
    title: '相关年限',
    help: '相关经历年限，重叠时间不重复计算',
  },
  { key: 'industry', title: '行业背景', help: '行业经验与业务场景的契合程度' },
  { key: 'education', title: '学历资格', help: '职位明确要求的学历与资格条件' },
]
export const newAi = (): AiConfig => ({
  base_url: 'https://api.openai.com/v1',
  model: '',
  api_key_env: 'default_ai',
  batch_size: 5,
  timeout_seconds: 90,
  prompt_version: 'evidence-v1',
})
export const newRules = (): Rules => ({
  weights: [40, 25, 20, 10, 5],
  threshold: 80,
  minimum_core_coverage: 70,
  validity_months: 12,
  redelivery_months: 12,
})
export const newBoss = (): BossConfig => ({
  keywords: ['Rust'],
  city_code: '101020100',
  salary_min_yuan: null,
  salary_max_yuan: null,
  max_jobs: 30,
  max_scrolls: 5,
  delay_min_seconds: 5,
  delay_max_seconds: 10,
  max_run_minutes: 30,
  daily_delivery_limit: 100,
  ai_override: null,
  rules_override: null,
})
export function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}
export { cityName } from './data/bossCities'
export const stateLabels: Record<string, string> = {
  running: '运行中',
  waiting_verification: '等待人工处理',
  completed: '已完成',
  failed: '执行失败',
  cancelled: '已停止',
  interrupted: '已中断',
  logged_in: '已登录',
  login_required: '等待扫码',
  verification: '需要验证',
  busy: '浏览器忙碌',
  browser_closed: '浏览器未打开',
  unchecked: '尚未检查',
  opening: '正在唤起窗口',
  unavailable: '状态暂不可用',
}
export const blacklistLabels: Record<string, string> = {
  company: '公司名称',
  job: '职位名称',
  recruiter: '招聘者',
  job_id: '职位标识',
}
export function jobStatus(v: any) {
  if (v.blacklist_reason) return { label: '已排除', tone: 'muted' }
  if (v.job.status === 'closed') return { label: '职位关闭', tone: 'muted' }
  if (v.salary_filter?.status === 'unknown')
    return { label: '月薪待确认', tone: 'amber' }
  if (v.salary_filter?.status === 'excluded')
    return { label: '月薪不符', tone: 'muted' }
  if (!v.matching) return { label: '待评分', tone: 'amber' }
  if (!v.current) return { label: '需重新评分', tone: 'amber' }
  if (v.eligible_preview) return { label: '高匹配', tone: 'green' }
  if (v.matching.recommendation === 'review')
    return { label: '待确认', tone: 'amber' }
  return { label: '未达条件', tone: 'muted' }
}
export function progressText(task: any) {
  const p = task.details?.progress
  const limit = task.kind === 'collect' ? task.details?.snapshot?.boss_config?.max_jobs : undefined
  const prefix = limit != null ? `本轮上限 ${limit} · ` : p?.phase === 'preparing_resume' ? '简历资料准备 · ' : ''
  if (!p) return `${prefix}正在检查与准备`
  const labels: Record<string, string> = {
    total: task.kind === 'collect' ? '已识别' : '待处理',
    saved: '已入库',
    new: '新增',
    scored: '已评分',
    reused: '复用',
    excluded: '排除',
    filtered: '过滤',
    salary_filtered: '月薪过滤',
    failed: '失败',
    sent: '已确认发送',
    skipped: '未发送',
    processed: '已处理',
    unknown: '待核验',
  }
  return prefix + Object.entries(labels)
    .filter(([key]) => p[key] !== undefined)
    .map(([key, label]) => `${label} ${p[key]}`)
    .join(' · ')
}
