<script setup lang="ts">
import { computed } from 'vue'
const props = defineProps<{ resume: { technical_skills?: string; skill_practices?: string } }>()
const skills = computed(() => (props.resume.technical_skills || '').split(/[\n,，、;；]/).map(s => s.trim()).filter(Boolean))
</script>
<template>
  <section v-if="skills.length || resume.skill_practices" class="resume-supplement">
    <h3>本人补充的技术与实践</h3>
    <p>随本次简历版本保存，与 PDF 正文分开标记，参与技能匹配。</p>
    <ul v-if="skills.length" class="resume-skill-tags" role="list" aria-label="本人确认熟悉的技术">
      <li v-for="skill in skills" :key="skill">{{ skill }}</li>
    </ul>
    <p v-if="resume.skill_practices" class="resume-practices">{{ resume.skill_practices }}</p>
  </section>
</template>
<style scoped>
.resume-supplement { margin-block: 16px; padding: 16px; border: 1px solid #dedff4; border-radius: 12px; background: #f8f8ff; overflow-wrap: anywhere; }
.resume-supplement h3 { margin: 0 0 8px; font-size: .9rem; }
.resume-supplement p { margin: 6px 0; font-size: .8rem; color: #535d70; line-height: 1.8; }
.resume-skill-tags { display: flex; flex-wrap: wrap; gap: 7px; margin: 10px 0; padding: 0; }
.resume-skill-tags li { display: block; padding: 3px 9px; border: 1px solid #d2d2ed; border-radius: 6px; background: #fff; color: #464299; font-size: .8rem; }
.resume-supplement .resume-practices { white-space: pre-wrap; }
</style>
