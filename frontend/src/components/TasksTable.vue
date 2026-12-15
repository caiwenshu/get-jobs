<script setup lang="ts">
import {
  ClockCircleOutlined,
  SearchOutlined,
  RobotOutlined,
} from '@ant-design/icons-vue'
import { progressText, stateLabels } from '../types'
import { utcTime } from '../api'
defineProps<{ tasks: any[] }>()
defineEmits<{ events: [task: any] }>()
</script>
<template>
  <div
    v-if="tasks.length"
    class="table-wrapper task-table"
    tabindex="0"
    role="region"
    aria-label="最近任务记录"
  >
    <table>
      <caption class="visually-hidden">
        当前账户最近运行的采集、评分与首次投递任务
      </caption>
      <thead>
        <tr>
          <th scope="col">任务类型</th>
          <th scope="col">执行状态</th>
          <th scope="col">处理进度</th>
          <th scope="col">开始时间</th>
          <th scope="col"><span class="visually-hidden">操作</span></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="task in tasks.slice(0, 6)" :key="task.id">
          <th scope="row">
            <span class="task-name"
              ><span
                class="mini-icon"
                :class="task.kind === 'collect' ? 'blue' : 'purple'"
                ><SearchOutlined
                  v-if="task.kind === 'collect'"
                  aria-hidden="true" /><RobotOutlined
                  v-else
                  aria-hidden="true" /></span
              >{{ task.kind === 'collect' ? '职位采集' : task.kind === 'deliver' ? '首次投递' : '简历匹配评分' }}</span
            >
          </th>
          <td data-label="执行状态">
            <span
              class="pill"
              :class="
                task.state === 'completed'
                  ? 'green'
                  : task.state === 'waiting_verification'
                    ? 'amber'
                    : task.state === 'running'
                    ? 'blue'
                    : task.state === 'failed'
                      ? 'red'
                      : 'muted'
              "
              >{{ stateLabels[task.state] || task.state }}</span
            >
          </td>
          <td data-label="处理进度" class="task-progress">
            {{ progressText(task) }}
          </td>
          <td data-label="开始时间" class="date-cell">
            {{ utcTime(task.created_at) }}
          </td>
          <td data-label="操作">
            <button
              type="button"
              class="text-button"
              @click="$emit('events', task)"
            >
              查看记录
            </button>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
  <div v-else class="empty-state compact">
    <span class="empty-icon"><ClockCircleOutlined aria-hidden="true" /></span
    ><strong>尚未运行任务</strong>
    <p>点击“开启职位采集”，在这里查看执行进度。</p>
  </div>
</template>
