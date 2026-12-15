<script setup lang="ts">
import { FileTextOutlined } from '@ant-design/icons-vue'
const title = defineModel<string>('title', { required: true })
const content = defineModel<string>('content', { required: true })
const technicalSkills = defineModel<string>('technicalSkills', { required: true })
const skillPractices = defineModel<string>('skillPractices', { required: true })
defineEmits<{ save: []; import: [event: Event] }>()
</script>

<template>
  <form
    id="resume-editor-form"
    class="editor-form"
    action="/api/resumes"
    method="post"
    aria-label="简历编辑表单"
    @submit.prevent="$emit('save')"
  >
    <p class="editor-intro">
      核对经历、日期和文字顺序后保存。保存会启用新版本，旧版本与评分历史保留。
    </p>
    <div class="upload-box">
      <FileTextOutlined aria-hidden="true" />
      <div>
        <strong>导入简历</strong>
        <p>
          文字版 PDF（最大 10MB / 30 页）、UTF-8 TXT / Markdown（最大
          256KB）。文件在本机提取文字，核对后保存。
        </p>
      </div>
      <label class="button secondary upload-button" for="resume-file"
        >选择文件</label
      ><input
        id="resume-file"
        class="visually-hidden"
        type="file"
        name="resume_file"
        accept=".pdf,.txt,.md,application/pdf,text/plain,text/markdown"
        @change="$emit('import', $event)"
      />
    </div>
    <div class="field">
      <label for="resume-title">简历名称 <span class="required">*</span></label
      ><input
        id="resume-title"
        v-model="title"
        name="title"
        required
        maxlength="200"
        autofocus
      />
    </div>
    <fieldset class="resume-skills-fields">
      <legend>本人确认的技术与实践</legend>
      <div class="field">
        <label for="resume-technical-skills">熟悉技术</label>
        <p id="resume-technical-help" class="field-hint">语言、框架、平台和工具均可填写，用逗号或换行分隔，最多64项、每项64字。技术名称及常见别名可直接匹配基础技术要求，不用在PDF中重复罗列；具体场景与项目能力结合实践判断。</p>
        <textarea id="resume-technical-skills" v-model="technicalSkills" name="technical_skills" rows="3" maxlength="4096" aria-describedby="resume-technical-help" autocorrect="off" autocapitalize="none" :spellcheck="false" placeholder="例如：Java、Python、iOS、Android、HTML、Jenkins、K8s、Docker、Shell"></textarea>
      </div>
      <div class="field">
        <label for="resume-skill-practices">技术实践补充</label>
        <p id="resume-practices-help" class="field-hint">按实际做过的任务补充，每行一项，最多12项、每行260字、总共3000字。例如构建、发布、重签和分发是移动端自动化实践；测试、UI操作或RPA可另外说明。审计会注明“本人补充”，不冒充PDF原文。</p>
        <textarea id="resume-skill-practices" v-model="skillPractices" name="skill_practices" rows="5" maxlength="3000" aria-describedby="resume-practices-help" placeholder="例如：搭建移动端自动化构建与分发流程，使用Jenkins/Shell完成Android发布、iOS重签和分发。请只填写本人实际掌握的内容。"></textarea>
      </div>
    </fieldset>
    <div class="field resume-content-field">
      <label for="resume-content"
        >简历正文 <span class="required">*</span
        ><span class="field-count"
          >{{ content.length.toLocaleString() }} 字</span
        ></label
      >
      <p id="resume-help" class="field-hint">
        50～60000 字。导入后请核对阅读顺序、经历和日期；扫描版 PDF 需先进行
        OCR。
      </p>
      <textarea
        id="resume-content"
        v-model="content"
        name="content"
        rows="18"
        required
        minlength="50"
        maxlength="60000"
        aria-describedby="resume-help"
        placeholder="粘贴个人简介、工作经历、项目经验、技能与教育经历……"
      ></textarea>
    </div>
  </form>
</template>

<style scoped>
.resume-skills-fields { min-inline-size: 0; padding: 16px; border: 1px solid #dcdfee; border-radius: 12px; }
.resume-skills-fields legend { padding-inline: 6px; font-weight: 600; }
.resume-skills-fields .field + .field { margin-block-start: 18px; }
.resume-skills-fields textarea { inline-size: 100%; max-inline-size: 100%; font: inherit; font-size: max(1rem, 1em); line-height: 1.7; resize: vertical; }
</style>
