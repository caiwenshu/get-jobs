// CJK radical-to-ideograph mappings from the Unicode Character Database.
// © 2026 Unicode, Inc. Unicode License v3: public/licenses/UNICODE-LICENSE.txt
// Source: https://www.unicode.org/Public/UCD/latest/ucd/CJKRadicals.txt
const radicals: Record<string, string> = {
  "⺦": "丬",
  "⺰": "纟",
  "⻅": "见",
  "⻈": "讠",
  "⻉": "贝",
  "⻋": "车",
  "⻐": "钅",
  "⻓": "长",
  "⻔": "门",
  "⻙": "韦",
  "⻚": "页",
  "⻛": "风",
  "⻜": "飞",
  "⻠": "饣",
  "⻢": "马",
  "⻥": "鱼",
  "⻦": "鸟",
  "⻧": "卤",
  "⻨": "麦",
  "⻩": "黄",
  "⻪": "黾",
  "⻬": "齐",
  "⻫": "斉",
  "⻮": "齿",
  "⻭": "歯",
  "⻰": "龙",
  "⻯": "竜",
  "⻳": "龟",
  "⻲": "亀"
}

export function normalizePdfText(text: string) {
  return text.normalize('NFKC').replace(/[\u2e80-\u2eff]/g, character => radicals[character] || character)
}
