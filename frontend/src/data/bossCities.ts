import dictionary from './boss-cities.json'

export const cityOptions = [dictionary.nationwide, ...dictionary.cities]
const byCode = new Map(cityOptions.map((city) => [city.code, city]))

export function cityName(code: string) {
  return byCode.get(code)?.name || '已保存地区（字典待更新）'
}

export function findCity(code: string) {
  return byCode.get(code)
}

export function searchCities(query: string) {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
  return cityOptions.filter((city) => {
    const text = `${city.name} ${city.province} ${city.pinyin}`.toLowerCase()
    return words.every((word) => text.includes(word))
  })
}
