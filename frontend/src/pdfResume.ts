import './pdfRuntimeCompat'
// The desktop WKWebView follows macOS's WebKit version. Use PDF.js's compatibility build.
import { getDocument, GlobalWorkerOptions, version } from 'pdfjs-dist/legacy/build/pdf.mjs'
import workerUrl from './pdfWorker?worker&url'
import type { ImportedResume } from './resumeImport'
import { pdfPageText } from './pdfTextLayout'

GlobalWorkerOptions.workerSrc = workerUrl

export async function extractPdf(file: File, signal: AbortSignal): Promise<ImportedResume> {
  const data = new Uint8Array(await file.arrayBuffer())
  signal.throwIfAborted()
  const assets = new URL(`${import.meta.env.BASE_URL}pdfjs/${version}/`, location.origin).href
  const task = getDocument({ data, cMapUrl: `${assets}cmaps/`, cMapPacked: true,
    standardFontDataUrl: `${assets}standard_fonts/`,
    useWasm: false, disableFontFace: true, stopAtErrors: true })
  let timedOut = false
  const cancel = () => { void task.destroy().catch(() => undefined) }
  const timer = setTimeout(() => { timedOut = true; cancel() }, 30000)
  signal.addEventListener('abort', cancel, { once: true })
  try {
    const document = await task.promise
    if (document.numPages > 30) throw new Error('PDF 简历最多支持 30 页，请精简后重新导入。')
    const pages: string[] = []
    let emptyPages = 0, characters = 0
    for (let number = 1; number <= document.numPages; number++) {
      signal.throwIfAborted()
      const page = await document.getPage(number)
      const text = await page.getTextContent()
      const content = pdfPageText(text.items.filter(item => 'str' in item), page.getViewport({ scale: 1 }))
      if (!content) emptyPages++
      characters += [...content].length
      if (characters > 60000) throw new Error('PDF 文字超过 60000 字，请精简文件后重新导入。')
      pages.push(content)
      page.cleanup()
    }
    const content = pages.filter(Boolean).join('\n\n')
    if (!content) throw new Error('此 PDF 没有可提取的文字，可能是扫描件或图片简历。请先进行 OCR，或粘贴核对后的文字。')
    return { content, pages: document.numPages, emptyPages }
  } catch (error) {
    signal.throwIfAborted()
    if (timedOut) throw new Error('PDF 解析超过 30 秒，请精简文件后重试。')
    if (error instanceof Error && error.name === 'PasswordException')
      throw new Error('PDF 已加密，请先解除密码保护后重新导入。')
    if (error instanceof Error && ['InvalidPDFException', 'UnknownErrorException'].includes(error.name))
      throw new Error('PDF 文件损坏或格式无法读取，请重新导出 PDF 后重试。')
    throw error
  } finally {
    clearTimeout(timer)
    signal.removeEventListener('abort', cancel)
    await task.destroy().catch(() => undefined)
  }
}
