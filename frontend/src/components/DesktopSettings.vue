<script setup lang="ts">
import { nextTick, onMounted, ref } from 'vue'
import { request } from '../api'

const info = ref<{ data_dir: string; database: string; diagnostics_available?: boolean }>()
const busy = ref(false), error = ref(''), notice = ref('')
const exporting = ref(false), diagnosticNotice = ref(''), diagnosticError = ref('')
async function exportDiagnostics() {
  if (exporting.value) return
  exporting.value = true; diagnosticNotice.value = ''; diagnosticError.value = ''
  try {
    const result = await request<{ saved: boolean; cancelled: boolean; path?: string; event_count: number; truncated: boolean }>('/desktop/diagnostics/export', 'POST')
    diagnosticNotice.value = result.saved
      ? `诊断文件已保存：${result.path}。包含 ${result.event_count} 条运行记录${result.truncated ? '（仅保留最新记录）' : ''}，可手动分享给开发者。`
      : '已取消导出，未保存文件。'
  } catch (e) {
    diagnosticError.value = e instanceof Error ? e.message : String(e)
    await nextTick(); document.getElementById('diagnostic-error')?.focus()
  } finally { exporting.value = false }
}
onMounted(async () => {
  try { info.value = await request('/desktop') }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) }
})
async function backup() {
  busy.value = true; error.value = ''; notice.value = ''
  try {
    const result = await request<{ path: string; note: string }>('/desktop/backup', 'POST')
    notice.value = `备份已保存：${result.path}。${result.note}`
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { busy.value = false }
}
</script>

<template>
  <section class="panel desktop-settings" aria-labelledby="desktop-settings-title">
    <div class="panel-heading">
      <div><h2 id="desktop-settings-title">本机数据与备份</h2><p>本机数据随数据库一并备份。</p></div>
    </div>
    <div class="panel-body">
      <dl class="config-facts">
        <div class="full"><dt>业务数据库</dt><dd class="desktop-path">{{ info?.database || '正在读取…' }}</dd></div>
        <div class="full"><dt>账户浏览器与备份目录</dt><dd class="desktop-path">{{ info?.data_dir || '正在读取…' }}</dd></div>
      </dl>
      <p>API Key 在 AI 配置编辑表单内保存，数据库备份也会包含密钥；评分审计和诊断文件不包含密钥。</p>
      <p v-if="error" class="error-feedback" role="alert">{{ error }}</p>
      <p v-if="notice" role="status" class="desktop-path">{{ notice }}</p>
    </div>
    <div class="panel-footer"><span>备份包含职位、评分、投递记录及 AI 密钥，请仅本人保存。</span><button type="button" class="button secondary" :disabled="busy" @click="backup">{{ busy ? '处理中…' : '备份业务数据' }}</button></div>
  </section>
  <section class="panel desktop-settings" aria-labelledby="diagnostic-title">
    <div class="panel-heading"><div><h2 id="diagnostic-title">故障诊断</h2><p>遇到采集、评分或投递异常时，导出运行记录供开发者定位。</p></div></div>
    <div class="panel-body">
      <p id="diagnostic-help">导出最近 72 小时的版本信息、错误码、浏览器步骤和请求编号。不会包含原始日志、数据库、简历、职位正文、聊天、AI 交互正文或密钥，也不会自动上传。</p>
      <p>点击后选择保存位置，将 JSON 文件与出错时间、操作步骤一起分享给开发者即可。</p>
      <p v-if="info && !info.diagnostics_available" class="field-hint">当前进程尚未启用诊断导出，请更新并重新打开客户端。</p>
      <p id="diagnostic-status" role="status" class="desktop-path">{{ diagnosticNotice }}</p>
      <p v-if="diagnosticError" id="diagnostic-error" tabindex="-1" class="error-feedback">{{ diagnosticError }}</p>
    </div>
    <div class="panel-footer"><span>最多导出最新 5,000 条记录。</span><button type="button" class="button secondary" :disabled="exporting || !info?.diagnostics_available" aria-describedby="diagnostic-help" @click="exportDiagnostics">{{ exporting ? '正在选择位置或保存…' : '导出诊断文件' }}</button></div>
  </section>
</template>

<style scoped>
.desktop-settings { margin-block-start: 1.5rem; }
.desktop-path { overflow-wrap: anywhere; }
.field input { font-size: max(1rem, 1em); min-height: 3rem; }
</style>
