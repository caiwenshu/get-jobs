import type { Page } from '@playwright/test'
import { mockWorkspace } from './fixtures'

export async function mockScoreAudit(page: Page) {
  const workspace = await mockWorkspace(page)
  const base =
    '你是简历与职位匹配评估器。只使用原文证据判断技能、职责、行业和学历要求，不推测经历。实际项目职责比关键词数量更重要，缺少证据时说明待确认。'.repeat(
      3,
    )
  const active: Record<string, any> = {
    'account-a': {
      id: null,
      title: '内置评分规则 v1',
      content: base,
      content_hash: 'default-hash',
      source: 'builtin',
    },
    'account-b': {
      id: null,
      title: '备用账户默认规则',
      content: base,
      content_hash: 'default-hash-b',
      source: 'builtin',
    },
  }
  const versions: Record<string, any[]> = { 'account-a': [], 'account-b': [] }
  const records: Record<string, any[]> = { 'account-a': [], 'account-b': [] }
  const savedReviews: any[] = [],
    savedPrompts: any[] = []
  for (let i = 0; i < 23; i++) {
    const view = workspace.jobs[i % workspace.jobs.length]
    const snapshot = structuredClone(view.job)
    snapshot.title =
      i === 0 ? 'Rust 后端开发工程师' : `审计样本 ${i} · ${snapshot.title}`
    const failed = i === 1,
      legacy = i === 2
    if (failed) snapshot.title = '引用错误 · 后端研发工程师'
    if (legacy) snapshot.title = '历史评分 · Rust 工程师'
    const assessment = structuredClone(workspace.jobs[0].matching.result)
    const call = legacy
      ? null
      : {
          id: `call-${i}`,
          account_id: 'account-a',
          task_id: 'task-score',
          batch_no: i + 1,
          prompt_name: '内置评分规则 v1',
          prompt_hash: 'default-hash',
          prompt_content: base,
          model: 'deepseek-flash',
          state: 'succeeded',
          timeout_seconds: 90,
          endpoint: 'https://api.deepseek.com/chat/completions',
          input_tokens: 1234,
          output_tokens: 380,
          elapsed_ms: 1680,
          request_json: {
            model: 'deepseek-flash',
            stream: false,
            thinking: { type: 'disabled' },
            messages: [
              {
                role: 'system',
                content: `${base}\n固定证据编号协议：只返回实际编号。`,
              },
              {
                role: 'user',
                content: JSON.stringify({
                  resume_profile: {
                    facts: [['skill', ['Rust'], 0]],
                    evidence: ['五年后端开发经验，熟悉 Rust、MySQL。'],
                  },
                  batch: {
                    jobs: [{ job_id: snapshot.id, title: snapshot.title }],
                  },
                }),
              },
            ],
          },
          response_json: {
            choices: [
              {
                message: {
                  content: failed
                    ? '{"results":[]}'
                    : JSON.stringify({ results: [assessment.assessment] }),
                },
                finish_reason: 'stop',
              },
            ],
            usage: { prompt_tokens: 1234, completion_tokens: 380 },
          },
          rules_json: workspace.rules,
        }
    records['account-a']!.push({
      audit: {
        id: `audit-${i}`,
        account_id: 'account-a',
        source_key: legacy ? 'match:legacy' : `call:call-${i}:job-${i}`,
        match_id: legacy ? 'legacy' : view.matching?.id,
        job_id: snapshot.id,
        outcome: failed ? 'failed' : 'success',
        score: failed ? null : 94 - i,
        job_snapshot: snapshot,
        result_json: failed ? null : assessment,
        error_code: failed ? 'ASSESSMENT_INVALID' : null,
        error_message: failed ? 'JD 引文缺失或不存在: responsibilities' : null,
        review_state: 'pending',
        created_at: '2026-12-07T06:00:00',
      },
      call,
      resume: workspace.resumes[0],
      historical_io_missing: legacy,
    })
  }
  const second = structuredClone(records['account-a']![0])
  second.audit.account_id = 'account-b'
  second.audit.source_key = 'call:other:other'
  second.audit.job_snapshot.title = '备用账户独立评分'
  records['account-b']!.push(second)
  await page.route('**/api/score-audits**', async (route) => {
    const req = route.request(),
      url = new URL(req.url()),
      body = req.postDataJSON()
    const account =
      body?.account_id ?? url.searchParams.get('account_id') ?? 'account-a'
    const path = decodeURIComponent(url.pathname)
    const accountRecords = records[account] || []
    let data: any
    if (path.endsWith('/review')) {
      const key = path.slice('/api/score-audits/'.length, -'/review'.length)
      const record = accountRecords.find((r) => r.audit.source_key === key)
      if (!record)
        return route.fulfill({
          status: 400,
          json: { error: '记录不属于当前账户' },
        })
      savedReviews.push(structuredClone(body))
      record.audit.review_state = body.reviewed ? 'checked' : 'pending'
      record.audit.reviewed_at = body.reviewed ? '2026-12-07T10:00:00' : null
      data = {
        saved: true,
        source_key: key,
        review_state: record.audit.review_state,
        reviewed_at: record.audit.reviewed_at,
      }
    } else if (path === '/api/score-audits') {
      const query = url.searchParams.get('query') || '',
        outcome = url.searchParams.get('outcome'),
        review = url.searchParams.get('review_state')
      const found = accountRecords.filter(
        (r) =>
          (!query ||
            `${r.audit.job_snapshot.title} ${r.audit.job_snapshot.company}`.includes(
              query,
            )) &&
          (!outcome || r.audit.outcome === outcome) &&
          (!review || r.audit.review_state === review),
      )
      const p = Number(url.searchParams.get('page') || 1)
      data = {
        items: found.slice((p - 1) * 20, p * 20).map((r) => ({
          source_key: r.audit.source_key,
          job_id: r.audit.job_id,
          job_title: r.audit.job_snapshot.title,
          company: r.audit.job_snapshot.company,
          outcome: r.audit.outcome,
          score: r.audit.score,
          review_state: r.audit.review_state,
          model: r.call?.model,
          prompt_name: r.call?.prompt_name,
          call_id: r.call?.id,
          created_at: r.audit.created_at,
          legacy: r.historical_io_missing ? 1 : 0,
        })),
        total: found.length,
        page: p,
        page_size: 20,
      }
    } else
      data = accountRecords.find((r) => {
        const key = path.slice('/api/score-audits/'.length)
        return (
          r.audit.source_key === key ||
          (key.startsWith('match:') && r.audit.match_id === key.slice(6))
        )
      })
    if (!data)
      return route.fulfill({
        status: 400,
        json: { error: '记录不存在或不属于当前账户' },
      })
    await route.fulfill({ status: 200, json: data })
  })
  await page.route('**/api/ai/prompts**', async (route) => {
    const req = route.request(),
      url = new URL(req.url()),
      body = req.postDataJSON()
    const account =
      body?.account_id ?? url.searchParams.get('account_id') ?? 'account-a'
    if (req.method() === 'POST' && url.pathname.endsWith('/activate')) {
      const id = url.pathname.split('/')[4],
        version = versions[account]!.find((v) => v.id === id)
      if (!version)
        return route.fulfill({ status: 400, json: { error: '版本不存在' } })
      versions[account]!.forEach((v) => {
        v.active_key = v.id === id ? account : null
      })
      active[account] = { ...version, source: 'version' }
      return route.fulfill({ status: 200, json: { activated: true } })
    }
    if (req.method() === 'POST') {
      savedPrompts.push(structuredClone(body))
      const version = {
        id: `version-${savedPrompts.length}`,
        ...body,
        content_hash: `hash-${savedPrompts.length}`,
        active_key: account,
        created_at: '2026-12-07T07:00:00',
      }
      versions[account]!.forEach((v) => {
        v.active_key = null
      })
      versions[account]!.unshift(version)
      active[account] = { ...version, source: 'version' }
      return route.fulfill({ status: 200, json: { version, saved: true } })
    }
    await route.fulfill({
      status: 200,
      json: {
        active: active[account],
        default: { content: base },
        versions: versions[account],
        evidence_protocol: '固定编号协议',
        profile_instructions: '固定简历证据规则',
      },
    })
  })
  return { workspace, records, versions, active, savedReviews, savedPrompts }
}
