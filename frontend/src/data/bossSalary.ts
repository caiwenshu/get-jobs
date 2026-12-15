import dictionary from './boss-salary-bands.json'
import type { BossConfig } from '../types'

type SalaryRange = Pick<BossConfig, 'salary_min_yuan' | 'salary_max_yuan'>

// Keys identify local choices only; live Boss search codes are read by Rust from the page.
export const salaryOptions = dictionary.bands

export function findSalaryBand(range: SalaryRange) {
  return salaryOptions.find(
    band => band.min_yuan === (range.salary_min_yuan ?? null)
      && band.max_yuan === (range.salary_max_yuan ?? null),
  )
}

export function salaryName(range: SalaryRange) {
  const band = findSalaryBand(range)
  if (band) return band.name
  const min = range.salary_min_yuan?.toLocaleString('zh-CN') ?? '不限'
  const max = range.salary_max_yuan?.toLocaleString('zh-CN') ?? '不限'
  return `${min}～${max} 元/月（原自定义范围）`
}
