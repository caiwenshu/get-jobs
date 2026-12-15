import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: './scripts',
  testMatch: 'readme-screenshots.ts',
  workers: 1,
  timeout: 60000,
  outputDir: './test-results/readme',
  use: {
    baseURL: 'http://127.0.0.1:8099',
    channel: 'chrome',
    headless: true,
    viewport: { width: 1440, height: 1120 },
    deviceScaleFactor: 1,
    locale: 'zh-CN',
    timezoneId: 'Asia/Shanghai',
    colorScheme: 'light',
    reducedMotion: 'reduce',
    serviceWorkers: 'block',
  },
  webServer: {
    command: 'pnpm exec vite preview --host 127.0.0.1 --port 8099 --strictPort',
    url: 'http://127.0.0.1:8099',
    reuseExistingServer: false,
  },
})
