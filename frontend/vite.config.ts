import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import { pdfAssets } from './pdfAssets'
import { readFileSync } from 'node:fs'
const { version } = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8'))
export default defineConfig({
  define: { 'import.meta.env.VITE_APP_VERSION': JSON.stringify(version) },
  // macOS 13's initial WKWebView uses Safari 16; runtime library fallbacks stay explicit.
  build: { target: 'safari16' },
  plugins: [
    pdfAssets(),
    vue({
      template: {
        compilerOptions: { isCustomElement: (tag) => tag === 'search' },
      },
    }),
  ],
  server: {
    port: 5173,
    strictPort: true,
    proxy: { '/api': { target: 'http://127.0.0.1:8080', changeOrigin: true } },
  },
})
