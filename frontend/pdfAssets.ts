import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import type { Plugin } from 'vite'

// Keep PDF fonts/CMaps local in both Vite and the Rust-served production build.
export function pdfAssets(): Plugin {
  const root = new URL('./node_modules/pdfjs-dist/', import.meta.url)
  const { version } = JSON.parse(readFileSync(new URL('package.json', root), 'utf8'))
  const files = new Map<string, string>()
  for (const folder of ['cmaps', 'standard_fonts'])
    for (const name of readdirSync(new URL(`${folder}/`, root)))
      files.set(`pdfjs/${version}/${folder}/${name}`, fileURLToPath(new URL(`${folder}/${name}`, root)))
  files.set(`pdfjs/${version}/LICENSE`, fileURLToPath(new URL('LICENSE', root)))
  return {
    name: 'local-pdf-assets',
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const key = request.url?.split('?')[0]?.replace(/^\//, '') || ''
        const source = files.get(key)
        if (!source || !['GET', 'HEAD'].includes(request.method || '')) return next()
        response.setHeader('Content-Type', 'application/octet-stream')
        response.end(request.method === 'HEAD' ? undefined : readFileSync(source))
      })
    },
    generateBundle() {
      for (const [fileName, source] of files)
        this.emitFile({ type: 'asset', fileName, source: readFileSync(source) })
    },
  }
}
