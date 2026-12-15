import { describe, it, expect } from 'vitest'
import { pdfPageText, type PdfTextFragment } from '../src/pdfTextLayout'

const viewport = { transform: [1, 0, 0, -1, 0, 800], width: 600 }
function fragment(
  str: string,
  x: number,
  y: number,
  width = str.length * 10,
  height = 10,
  hasEOL = false,
): PdfTextFragment {
  return {
    str,
    transform: [height, 0, 0, height, x, 800 - y],
    width,
    height,
    hasEOL,
    dir: 'ltr',
  }
}
describe('PDF reading order', () => {
  it('orders headings/body by coordinates even when school records are painted before projects and headings', () => {
    const items = [
      fragment('示例大学', 24, 578, 80, 12),
      fragment('本科', 138, 578),
      fragment('软件工程', 176, 578),
      fragment('2005-2009', 522, 577.25, 50),
      fragment('软件项目', 24, 80),
      fragment('负责后端接口开发与数据库维护', 24, 105),
      fragment('项目最后一条说明', 24, 505),
      fragment('教育经历', 24, 547, 60, 15),
      fragment('资格证书', 24, 624, 60, 15),
      fragment('英语证书', 24, 655),
    ]
    const text = pdfPageText(items, viewport)
    expect(text).toContain('示例大学 本科 软件工程 2005-2009')
    expect(text.indexOf('项目最后一条说明')).toBeLessThan(
      text.indexOf('教育经历'),
    )
    expect(text.indexOf('教育经历')).toBeLessThan(text.indexOf('示例大学'))
    expect(text.indexOf('示例大学')).toBeLessThan(text.indexOf('资格证书'))
    expect(text.indexOf('软件项目')).toBeLessThan(text.indexOf('负责后端'))
  })
  it('keeps right-aligned dates with the corresponding title despite font and baseline differences', () => {
    const text = pdfPageText(
      [
        fragment('2022-2025', 510, 99.25, 60),
        fragment('2020-2022', 510, 299.25, 60),
        fragment('前一个项目', 24, 100, 120, 14),
        fragment('后一个项目', 24, 300, 120, 14),
        fragment('前一个项目的职责', 24, 125, 220),
        fragment('后一个项目的职责', 24, 325, 220),
      ],
      viewport,
    )
    expect(text).toContain('前一个项目 2022-2025\n')
    expect(text).toContain('后一个项目 2020-2022\n')
  })
  it('ignores stream EOLs when fragments share one visual line', () => {
    expect(
      pdfPageText(
        [
          fragment('学历', 24, 100, 20, 10, true),
          fragment('本科', 60, 100, 20, 10, true),
        ],
        viewport,
      ),
    ).toBe('学历 本科')
  })
  it('joins adjacent Chinese and split Latin glyphs without inventing spaces within words', () => {
    expect(
      pdfPageText(
        [
          fragment('信息与', 24, 100, 30),
          fragment('计算科学', 54, 100, 40),
          fragment('Ru', 24, 120, 12),
          fragment('st', 36, 120, 10),
          fragment('开发', 60, 120, 20),
        ],
        viewport,
      ),
    ).toBe('信息与计算科学\nRust 开发')
  })
  it('retains explicit whitespace fragments even if their reported width overlaps the next token', () => {
    expect(
      pdfPageText(
        [
          fragment('A', 24, 100, 6),
          fragment(' ', 30, 100, 300),
          fragment('B', 30, 100, 6),
        ],
        viewport,
      ),
    ).toBe('A B')
  })
  it('normalizes PDF radicals and preserves source text including Unicode', () => {
    expect(
      pdfPageText(
        [
          fragment('⼯作经历', 24, 100),
          fragment('C++ / Rust：负责服务开发', 24, 120),
        ],
        viewport,
      ),
    ).toBe('工作经历\nC++ / Rust:负责服务开发')
  })
  it('reads two clear independent columns top to bottom instead of mixing their lines', () => {
    const items = [0, 1, 2].flatMap((i) => [
      fragment(`左栏第${i}行`, 24, 100 + i * 20, 100),
      fragment(`右栏第${i}行`, 340, 100 + i * 20, 100),
    ])
    expect(pdfPageText(items, viewport)).toBe(
      '左栏第0行\n左栏第1行\n左栏第2行\n\n右栏第0行\n右栏第1行\n右栏第2行',
    )
  })
  it('does not classify three aligned timeline dates as a separate column', () => {
    const items = [0, 1, 2].flatMap((i) => [
      fragment(`工作单位${i}`, 24, 100 + i * 50, 100),
      fragment(`202${i}-202${i + 1}`, 500, 100 + i * 50, 70),
    ])
    expect(pdfPageText(items, viewport).split('\n').filter(Boolean)).toEqual([
      '工作单位0 2020-2021',
      '工作单位1 2021-2022',
      '工作单位2 2022-2023',
    ])
  })
  it('uses the page viewport for scaling and translated origins', () => {
    const items = [fragment('内容', 24, 140), fragment('标题', 24, 100)]
    expect(
      pdfPageText(items, { transform: [2, 0, 0, -2, 12, 1600], width: 1200 }),
    ).toBe('标题\n内容')
  })
  it('preserves source order if geometry is invalid or writing is vertical', () => {
    const items = [
      fragment('原第一行', 24, 300, 50, 10, true),
      fragment('原第二行', 24, 100),
    ]
    items[0].transform[4] = NaN
    expect(pdfPageText(items, viewport)).toBe('原第一行\n原第二行')
    items[0] = fragment('原第一行', 24, 300, 50, 10, true)
    items[0].dir = 'ttb'
    expect(pdfPageText(items, viewport)).toBe('原第一行\n原第二行')
  })
  it('returns empty text for blank pages and keeps separate close text rows separate', () => {
    expect(pdfPageText([], viewport)).toBe('')
    expect(
      pdfPageText(
        [
          fragment('', 24, 100, 0, 10, true),
          fragment('上行', 24, 100),
          fragment('下行', 24, 110),
        ],
        viewport,
      ),
    ).toBe('上行\n下行')
  })
  it('ignores unpositioned whitespace without falling back to a wrong body stream order', () => {
    const space = fragment(' ', 0, 0)
    space.transform = [0, 0, 0, 0, 0, 0]
    expect(
      pdfPageText(
        [fragment('正文', 24, 140), space, fragment('标题', 24, 100)],
        viewport,
      ),
    ).toBe('标题\n正文')
  })
})
