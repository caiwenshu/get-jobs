<script setup lang="ts">
import { ref } from 'vue'
import type { AiConfig } from '../types'
defineProps<{ prefix: string; autofocus?: boolean; desktop?: boolean }>()
const visible = ref(false)
const model = defineModel<AiConfig>({ required: true })
</script>

<template>
  <div class="field-grid">
    <div class="field full">
      <label :for="`${prefix}-url`"
        >接口基础地址 <span class="required">*</span></label
      ><span :id="`${prefix}-url-help`" class="field-hint"
        >填写模型服务的基础地址，例如 https://api.openai.com/v1。</span
      ><input
        :id="`${prefix}-url`"
        v-model="model.base_url"
        :autofocus="autofocus"
        name="base_url"
        type="url"
        required
        autocomplete="url"
        autocapitalize="none"
        spellcheck="false"
        :aria-describedby="`${prefix}-url-help`"
      />
    </div>
    <div class="field">
      <label :for="`${prefix}-model`"
        >模型名称 <span class="required">*</span></label
      ><input
        :id="`${prefix}-model`"
        v-model="model.model"
        name="model"
        required
        maxlength="200"
        placeholder="填写服务商提供的模型名称"
        autocapitalize="none"
        spellcheck="false"
      />
    </div>
    <div class="field full">
      <label :for="`${prefix}-key`">API Key</label>
      <input :id="`${prefix}-key`" v-model="model.api_key" name="api_key"
        :type="visible ? 'text' : 'password'" maxlength="8192" autocomplete="new-password"
        autocorrect="off" autocapitalize="none" spellcheck="false"
        :aria-describedby="`${prefix}-key-help`" />
      <span :id="`${prefix}-key-help`" class="field-hint">{{ model.has_api_key ? '已保存密钥，留空保留原值；填写新密钥会替换。' : '首次使用请填写密钥。' }} 与本表单其他配置一起保存到数据库，不回显；数据库备份包含密钥。</span>
      <button type="button" class="text-button" :aria-pressed="visible" @click="visible = !visible">{{ visible ? '隐藏密钥' : '显示密钥' }}</button>
    </div>
    <div class="field">
      <label :for="`${prefix}-batch`">每批匹配职位数</label>
      <div class="input-unit">
        <input
          :id="`${prefix}-batch`"
          v-model.number="model.batch_size"
          name="batch_size"
          type="number"
          min="1"
          max="10"
          required
        /><span>个 / 批</span>
      </div>
      <span class="field-hint"
        >配置请求上限，最多10个；核心技能明细模式实际每批最多3个，响应截断时会拆小重试。</span
      >
    </div>
    <div class="field">
      <label :for="`${prefix}-timeout`">请求超时</label>
      <div class="input-unit">
        <input
          :id="`${prefix}-timeout`"
          v-model.number="model.timeout_seconds"
          name="timeout_seconds"
          type="number"
          min="10"
          max="300"
          required
        /><span>秒</span>
      </div>
    </div>
  </div>
</template>
