export interface ImportedResume {
  content: string
  pages?: number
  emptyPages?: number
}

export async function readResumeFile(file: File, signal: AbortSignal): Promise<ImportedResume> {
  const pdf = /\.pdf$/i.test(file.name)
  if (!pdf && !/\.(txt|md)$/i.test(file.name))
    throw new Error('请选择 PDF、UTF-8 TXT 或 Markdown 简历。')
  if (file.size > (pdf ? 10 * 1024 * 1024 : 256 * 1024))
    throw new Error(pdf ? 'PDF 简历最大支持 10MB。' : '文字简历最大支持 256KB。')
  signal.throwIfAborted()
  let result: ImportedResume
  if (pdf) {
    const { extractPdf } = await import('./pdfResume')
    signal.throwIfAborted()
    result = await extractPdf(file, signal)
  } else {
    try {
      result = { content: new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer()).trim() }
    } catch {
      throw new Error('文字文件不是有效的 UTF-8 编码，请转换后重新导入。')
    }
  }
  signal.throwIfAborted()
  if (!result.content.trim()) throw new Error('文件中没有可导入的文字。')
  if ([...result.content].length > 60000) throw new Error('简历文字超过 60000 字，请精简文件后重新导入。')
  return result
}
