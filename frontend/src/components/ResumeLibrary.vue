<script setup lang="ts">
import { FileTextOutlined } from '@ant-design/icons-vue'
import { utcTime } from '../api'
import type { Resume } from '../types'
import ResumeSupplement from './ResumeSupplement.vue'
import ResumeProfilePanel from './ResumeProfilePanel.vue'
defineProps<{ resumes: Resume[]; busy: boolean; hasAccount: boolean; accountId: string; activeTask?: any }>()
defineEmits<{ create: []; edit: [resume: Resume] }>()
</script>

<template>
  <div class="resume-grid">
    <section class="panel resume-preview">
      <div class="panel-heading">
        <div>
          <h2>当前用于匹配的简历</h2>
          <p>已保存的正文与经历，是 AI 评分的依据。</p>
        </div>
        <button
          v-if="resumes[0]"
          type="button"
          class="button secondary"
          :disabled="busy"
          @click="$emit('edit', resumes[0])"
        >
          修改简历
        </button>
      </div>
      <div v-if="resumes[0]" class="panel-body">
        <div class="resume-preview-heading">
          <h3>{{ resumes[0].title }}</h3>
          <span class="pill green">当前版本</span>
        </div>
        <p class="field-hint">
          {{ utcTime(resumes[0].created_at) }} ·
          {{ resumes[0].content.length.toLocaleString() }} 字
        </p>
        <ResumeSupplement :resume="resumes[0]" />
        <ResumeProfilePanel :account-id="accountId" :resume="resumes[0]" :active-task="activeTask" />
        <div class="resume-saved-content">{{ resumes[0].content }}</div>
      </div>
      <div v-else class="empty-state">
        <FileTextOutlined aria-hidden="true" /><strong>尚未保存简历</strong>
        <p>导入 PDF、TXT、Markdown，或粘贴正文后保存。</p>
        <button
          type="button"
          class="button primary"
          :disabled="busy || !hasAccount"
          @click="$emit('create')"
        >
          添加第一份简历
        </button>
      </div>
    </section>
    <section class="panel version-panel">
      <div class="panel-heading">
        <div>
          <h2>简历版本</h2>
          <p>当前账户的历史记录</p>
        </div>
        <span class="subtle-count">{{ resumes.length }} 份</span>
      </div>
      <div class="version-list">
        <details v-for="(resume, index) in resumes" :key="resume.id">
          <summary>
            <span class="mini-icon" :class="index === 0 ? 'purple' : 'muted'"
              ><FileTextOutlined aria-hidden="true" /></span
            ><span
              ><strong>{{ resume.title }}</strong
              ><small>{{ utcTime(resume.created_at) }}</small></span
            ><span v-if="index === 0" class="pill green small-pill">当前</span>
          </summary>
          <div class="version-content">
            <ResumeSupplement :resume="resume" />
            <p>{{ resume.content }}</p>
            <button
              type="button"
              class="text-button"
              :disabled="busy"
              @click="$emit('edit', resume)"
            >
              基于此版本修改
            </button>
          </div>
        </details>
        <div v-if="!resumes.length" class="empty-state compact">
          <p>保存后在这里查看版本记录。</p>
        </div>
      </div>
      <div class="version-note">
        修改简历会保存并启用新版本。旧版本与原评分历史保留。
      </div>
    </section>
  </div>
</template>
