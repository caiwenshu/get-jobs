<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { cityOptions, findCity, searchCities } from '../data/bossCities'

const model = defineModel<string>({ required: true })
const query = ref('')
const matches = computed(() => searchCities(query.value))
const current = computed(() => findCity(model.value))
const keepCurrent = computed(
  () =>
    !!model.value && !matches.value.some((city) => city.code === model.value),
)
const groups = computed(() => {
  const grouped = new Map<string, typeof cityOptions>()
  for (const city of matches.value) {
    const name = city.province || '全国范围'
    if (!grouped.has(name)) grouped.set(name, [])
    grouped.get(name)!.push(city)
  }
  return [...grouped].map(([name, cities]) => ({ name, cities }))
})
watch(model, () => {
  query.value = ''
})
function searchEnter(event: KeyboardEvent) {
  if (!event.isComposing) event.preventDefault()
}
</script>

<template>
  <div class="city-picker">
    <div class="field">
      <label for="boss-city-search">搜索城市</label>
      <input
        id="boss-city-search"
        v-model="query"
        name="city_search"
        type="search"
        maxlength="100"
        placeholder="城市、省份或拼音，如深圳 / 广东 / shenzhen"
        aria-describedby="boss-city-search-help"
        @keydown.enter="searchEnter"
      />
      <span id="boss-city-search-help" class="field-hint">
        {{
          query.trim()
            ? `找到 ${matches.length} 项，请在下方选择`
            : `可选 ${cityOptions.length - 1} 个城市及全国，无需填写编号`
        }}
      </span>
    </div>
    <div class="field">
      <label for="boss-city"
        >期望工作城市 <span class="required">*</span></label
      >
      <select
        id="boss-city"
        v-model="model"
        name="city_code"
        required
        aria-describedby="boss-city-help"
      >
        <option value="">请选择城市</option>
        <optgroup v-if="keepCurrent" label="当前已选（保留原值）">
          <option :value="model">
            {{
              current
                ? `${current.name} · ${current.province || '全国范围'}`
                : '已保存地区（字典待更新）'
            }}
          </option>
        </optgroup>
        <optgroup v-for="group in groups" :key="group.name" :label="group.name">
          <option
            v-for="city in group.cities"
            :key="city.code"
            :value="city.code"
          >
            {{ city.name }}
          </option>
        </optgroup>
      </select>
      <span id="boss-city-help" class="field-hint">
        {{
          model && !current
            ? '原地区暂未收录，可保留原值或重新选择；不会自动换成其他城市。'
            : '搜索只筛选选项；选好后点击保存配置。'
        }}
      </span>
    </div>
  </div>
</template>

<style scoped>
.city-picker {
  display: grid;
  grid-column: 1 / -1;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 20px 22px;
  min-inline-size: 0;
}

@media (max-width: 620px) {
  .city-picker {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
