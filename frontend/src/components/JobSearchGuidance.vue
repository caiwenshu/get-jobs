<script setup lang="ts">
import { useId } from 'vue'
import {
  PlayCircleOutlined,
  FileTextOutlined,
  LinkOutlined,
} from '@ant-design/icons-vue'

const headingId = useId()
</script>

<template>
  <section class="panel section usage-guidance" :aria-labelledby="headingId">
    <div class="panel-heading">
      <div>
        <h2 :id="headingId">筛选与初步联系，后续由你推进</h2>
        <p>采集、评分和首次投递均由你点击触发；HR 反馈请在 Boss 查看。</p>
      </div>
    </div>
    <ul class="panel-body usage-principles" role="list">
      <li>
        <PlayCircleOutlined aria-hidden="true" />
        <h3>手动点击，分步执行</h3>
        <p>
          依次点击职位采集、简历匹配评分和一键投递，各步骤独立执行。
          任务可手动停止；没有定时启动，本轮结束后不会自动重启。
        </p>
      </li>
      <li>
        <FileTextOutlined aria-hidden="true" />
        <h3>用岗位与真实经历写问候</h3>
        <p>
          按各岗位要求选择简历中可证明的优势，生成首次联系草稿。
          不靠随机改词反复触达，不虚构经历或承诺面试安排。
        </p>
      </li>
      <li>
        <LinkOutlined aria-hidden="true" />
        <h3>HR 回复后本人接手</h3>
        <p>
          切回 Boss 手机端深入沟通，确认简历、薪资与面试安排。
          后续由本人推进，工具不代答 HR 或自动追聊。
        </p>
      </li>
    </ul>
    <p class="usage-note">
      访问间隔和 AI
      问候都不能保证避免平台限制或获得回复；每日额度是上限，不是任务目标。
    </p>
  </section>
</template>

<style scoped>
.usage-principles {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 240px), 1fr));
  gap: 16px;
  margin: 0;
  list-style: none;
}

.usage-principles li {
  min-inline-size: 0;
  padding: 18px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: #f7fafc;
}

.usage-principles .anticon {
  color: var(--primary);
  font-size: 21px;
}

.usage-principles h3 {
  margin-block: 12px 8px;
  font-size: 0.8125rem;
}

.usage-principles p {
  color: #57657a;
  font-size: 0.75rem;
  overflow-wrap: anywhere;
}

.usage-note {
  padding: 16px 24px;
  border-block-start: 1px solid var(--border);
  color: #626d7c;
  background: #fafcfe;
  font-size: 0.6875rem;
}

@media (max-width: 620px) {
  .usage-note {
    padding-inline: 18px;
  }
}
</style>
