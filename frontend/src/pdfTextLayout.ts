import { normalizePdfText } from './data/cjkRadicals'

/** PDF painting order is not reading order: headings and body can be separate streams. */
export interface PdfTextFragment {
  str: string
  transform: number[]
  width: number
  height: number
  dir?: string
  hasEOL?: boolean
}
interface Fragment {
  text: string
  x: number
  y: number
  width: number
  height: number
  index: number
}
interface Line {
  y: number
  height: number
  fragments: Fragment[]
}

function clean(text: string) {
  return normalizePdfText(text)
    .replace(/\u0000/g, '')
    .replace(/[ \t]+\n/g, '\n')
    .trim()
}
function sourceOrder(items: readonly PdfTextFragment[]) {
  let text = ''
  for (const item of items) {
    if (/[A-Za-z0-9]$/.test(text) && /^[A-Za-z0-9]/.test(item.str)) text += ' '
    text += item.str + (item.hasEOL ? '\n' : '')
  }
  return clean(text)
}
function linesOf(fragments: readonly Fragment[]): Line[] {
  const lines: Line[] = []
  for (const fragment of [...fragments].sort(
    (a, b) => a.y - b.y || a.x - b.x || a.index - b.index,
  )) {
    // Anchor each row once; a tolerance comparator alone is non-transitive and mixes rows.
    const last = lines.at(-1)
    if (
      last &&
      Math.abs(fragment.y - last.y) <=
        Math.max(0.75, Math.min(last.height, fragment.height) * 0.3)
    ) {
      last.fragments.push(fragment)
      last.height = Math.min(last.height, fragment.height)
    } else
      lines.push({
        y: fragment.y,
        height: fragment.height,
        fragments: [fragment],
      })
  }
  return lines
}
function lineText(line: Line) {
  let text = '',
    previous: Fragment | undefined,
    explicitSpace = false
  for (const fragment of [...line.fragments].sort(
    (a, b) => a.x - b.x || a.index - b.index,
  )) {
    if (!fragment.text.trim()) {
      explicitSpace = true
      continue
    }
    if (previous) {
      const gap = fragment.x - previous.x - previous.width
      if (
        explicitSpace ||
        /^\s/u.test(fragment.text) ||
        /\s$/u.test(previous.text) ||
        gap > Math.max(0.4, Math.min(previous.height, fragment.height) * 0.15)
      )
        text += ' '
    }
    text += fragment.text.trim()
    previous = fragment
    explicitSpace = false
  }
  return text
}
function renderLines(fragments: readonly Fragment[]) {
  const lines = linesOf(fragments).filter((line) =>
    line.fragments.some((fragment) => fragment.text.trim()),
  )
  const gaps = lines
    .slice(1)
    .map((line, i) => line.y - lines[i].y)
    .filter((gap) => gap > 0)
    .sort((a, b) => a - b)
  const usualGap = gaps[Math.floor(gaps.length / 2)] ?? 0
  return lines
    .map(
      (line, i) =>
        (i && usualGap && line.y - lines[i - 1].y > usualGap * 1.6
          ? '\n'
          : '') + lineText(line),
    )
    .join('\n')
}

/** Split only unambiguous independent columns; right-aligned record dates stay inline. */
function columns(
  fragments: readonly Fragment[],
  pageWidth: number,
): Fragment[][] {
  const visible = fragments.filter((f) => f.text.trim())
  const intervals = visible
    .map((f) => [f.x, f.x + f.width])
    .sort((a, b) => a[0] - b[0])
  let right = intervals[0]?.[1] ?? 0
  const cuts: { x: number; gap: number }[] = []
  for (const [start, end] of intervals.slice(1)) {
    if (start - right > Math.max(24, pageWidth * 0.06))
      cuts.push({ x: (start + right) / 2, gap: start - right })
    right = Math.max(right, end)
  }
  // A date column is part of the corresponding record, not a separate reading region.
  const isDate = (text: string) =>
    /^[\d\s./:~～—–\-年月日至今()（）]+$/u.test(text.trim())
  for (const cut of cuts.sort((a, b) => b.gap - a.gap)) {
    const left = fragments.filter((f) => f.x < cut.x),
      right = fragments.filter((f) => f.x >= cut.x)
    const contentLines = (items: Fragment[]) =>
      linesOf(items.filter((f) => f.text.trim() && !isDate(f.text)))
    if (contentLines(left).length >= 3 && contentLines(right).length >= 3)
      return [...columns(left, pageWidth), ...columns(right, pageWidth)]
  }
  return [[...fragments]]
}

export function pdfPageText(
  items: readonly PdfTextFragment[],
  viewport: { transform: number[]; width: number },
): string {
  const v = viewport.transform
  const scale = Math.hypot(v[0], v[1])
  if (
    v.length !== 6 ||
    !v.every(Number.isFinite) ||
    !Number.isFinite(scale) ||
    scale <= 0
  )
    return sourceOrder(items)
  const fragments: Fragment[] = []
  for (const [index, item] of items.entries()) {
    if (!item.str.replace(/\u0000/g, '').length) continue
    const whitespace = !item.str.replace(/\u0000/g, '').trim()
    const t = item.transform
    // Preserve all text in source order when geometry/vertical layout cannot be resolved.
    if (
      t.length !== 6 ||
      !t.every(Number.isFinite) ||
      !Number.isFinite(item.width) ||
      item.width < 0 ||
      item.dir === 'ttb' ||
      item.dir === 'rtl'
    ) {
      if (whitespace) continue
      return sourceOrder(items)
    }
    const a = v[0] * t[0] + v[2] * t[1],
      b = v[1] * t[0] + v[3] * t[1]
    const height = Math.hypot(
      v[0] * t[2] + v[2] * t[3],
      v[1] * t[2] + v[3] * t[3],
    )
    if (a <= 0 || Math.abs(b) > Math.abs(a) * 0.15 || height <= 0) {
      if (whitespace) continue
      return sourceOrder(items)
    }
    fragments.push({
      text: normalizePdfText(item.str).replace(/\u0000/g, ''),
      x: v[0] * t[4] + v[2] * t[5] + v[4],
      y: v[1] * t[4] + v[3] * t[5] + v[5],
      width: item.width * scale,
      height,
      index,
    })
  }
  return clean(columns(fragments, viewport.width).map(renderLines).join('\n\n'))
}
