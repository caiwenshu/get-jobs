<script setup lang="ts">
import {
  AppstoreOutlined,
  SearchOutlined,
  TeamOutlined,
  FileTextOutlined,
  RobotOutlined,
  StopOutlined,
  AuditOutlined,
  ArrowRightOutlined,
  CloseOutlined,
} from '@ant-design/icons-vue'
import type { Page } from '../types'
const appVersion = import.meta.env.VITE_APP_VERSION
defineProps<{ current: Page; mobile?: boolean }>()
defineEmits<{ navigate: [page: Page]; close: [] }>()
const items = [
  { key: 'workbench' as Page, label: '求职工作台', icon: AppstoreOutlined },
  { key: 'jobs' as Page, label: '职位与评分', icon: SearchOutlined },
  { key: 'delivery' as Page, label: '职位投递', icon: ArrowRightOutlined },
  { key: 'account' as Page, label: 'Boss 账户', icon: TeamOutlined },
  { key: 'resume' as Page, label: '我的简历', icon: FileTextOutlined },
  { key: 'ai' as Page, label: 'AI 与评分规则', icon: RobotOutlined },
  { key: 'audit' as Page, label: '评分审计', icon: AuditOutlined },
  { key: 'blacklist' as Page, label: '黑名单', icon: StopOutlined },
]
</script>
<template>
  <div class="side-inner">
    <div class="brand">
      <span class="brand-symbol" aria-hidden="true"
        ><span></span><span></span><span></span><span></span
      ></span>
      <div>
        <strong>Get Jobs<span class="brand-dot">.</span></strong
        ><span class="brand-caption">让机会与能力相遇</span>
      </div>
      <button
        v-if="mobile"
        type="button"
        class="icon-button nav-close"
        aria-label="关闭导航"
        @click="$emit('close')"
      >
        <CloseOutlined aria-hidden="true" />
      </button>
    </div>
    <div class="nav-section-label">个人求职空间</div>
    <nav aria-label="主导航">
      <button
        v-for="item in items"
        :key="item.key"
        type="button"
        class="nav-item"
        :class="{ active: current === item.key }"
        :aria-current="current === item.key ? 'page' : undefined"
        @click="$emit('navigate', item.key)"
      >
        <component :is="item.icon" aria-hidden="true" /><span>{{
          item.label
        }}</span
        ><span
          v-if="current === item.key"
          class="nav-active-dot"
          aria-hidden="true"
        ></span>
      </button>
    </nav>
    <div class="side-bottom">
      <div class="phase-note">
        <span class="pill purple">采集 · 评分 · 首次投递</span
        ><strong>先匹配，再投递</strong>
        <p>审阅岗位与匹配依据。<br />HR 回复后，由你沟通和推进面试。</p>
        <button type="button" @click="$emit('navigate', 'workbench')">
          查看执行流程 <ArrowRightOutlined aria-hidden="true" />
        </button>
      </div>
      <div class="private-label">
        <span class="status-dot green"></span>个人私有部署<span>v{{ appVersion }}</span>
      </div>
    </div>
  </div>
</template>
