// Build-time only: end users receive the browser inside the .app, with no runtime download.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { mkdir, mkdtemp, readFile, rm, rename, writeFile, access } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { tmpdir } from 'node:os'
const root = dirname(dirname(fileURLToPath(import.meta.url)))
const lock = JSON.parse(await readFile(join(root, 'browser-lock.json'), 'utf8'))
const arch = process.argv[2] || process.arch
if (process.platform !== 'darwin' || !['x64', 'arm64'].includes(arch)) throw new Error('仅支持 macOS x64 / arm64')
const platform = `mac-${arch}`
const asset = lock.downloads[platform]
if (!asset || !/^https:\/\/storage.googleapis.com\/chrome-for-testing-public\//.test(asset.url)) throw new Error('浏览器锁定清单无效')
const manifestPath = join(root, 'resources/browser-manifest.json')
const appName = 'Google Chrome for Testing.app'
const destination = join(root, 'resources/browser')
try {
  const present = JSON.parse(await readFile(manifestPath, 'utf8'))
  await access(join(destination, appName, 'Contents/MacOS/Google Chrome for Testing'))
  if (present.version === lock.version && present.platform === platform) { console.log(`浏览器已就绪：${lock.version} ${platform}`); process.exit(0) }
} catch { /* missing resources are prepared below */ }
const temporary = await mkdtemp(join(tmpdir(), 'get-jobs-browser-'))
try {
  const archive = join(temporary, 'chrome.zip')
  console.log(`下载官方 Chrome for Testing ${lock.version} (${platform})`)
  execFileSync('/usr/bin/curl', ['--fail', '--location', '--retry', '2', '--max-time', '600', '--output', archive, asset.url], { stdio: 'inherit' })
  const hash = createHash('sha256')
  for await (const data of createReadStream(archive)) hash.update(data)
  const sha256 = hash.digest('hex')
  if (asset.sha256 && sha256 !== asset.sha256) throw new Error('浏览器下载校验和不一致')
  execFileSync('/usr/bin/ditto', ['-x', '-k', archive, temporary])
  const source = join(temporary, `chrome-${platform}`, appName)
  // CfT archives may be unsigned. Verify the pinned archive and Mach-O architecture;
  // macOS distribution signing belongs to the app packaging step.
  const binary = join(source, 'Contents/MacOS/Google Chrome for Testing')
  const architectures = execFileSync('/usr/bin/lipo', ['-archs', binary], { encoding: 'utf8' }).trim().split(/\s+/)
  if (!architectures.includes(arch === 'x64' ? 'x86_64' : 'arm64')) throw new Error('浏览器架构与目标架构不符')
  await mkdir(destination, { recursive: true })
  await rm(join(destination, appName), { recursive: true, force: true })
  await rename(source, join(destination, appName))
  await writeFile(manifestPath, JSON.stringify({ version: lock.version, platform, sha256, source: asset.url }, null, 2) + '\n')
  console.log(`浏览器已准备：SHA256 ${sha256}`)
} finally { await rm(temporary, { recursive: true, force: true }) }
