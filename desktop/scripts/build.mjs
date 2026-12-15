import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { readVersion, withVersionedBuild } from './version.mjs'
const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const command = process.argv[2] || 'build'
if (!['build', 'dev'].includes(command)) throw new Error('仅支持 build / dev')
if (process.platform !== 'darwin') throw new Error('首版仅支持 macOS')
const args = process.argv.slice(3)
if (args.some(arg => arg === '--config' || arg.startsWith('--config='))) throw new Error('资源清单由构建脚本检查，不能通过额外 --config 加入私人数据')
const targetIndex = args.indexOf('--target')
const target = args.find(arg => arg.startsWith('--target='))?.slice('--target='.length) ?? (targetIndex < 0 ? undefined : args[targetIndex + 1])
if (target && !['x86_64-apple-darwin', 'aarch64-apple-darwin'].includes(target)) throw new Error('仅支持两种 macOS 架构，分别构建，不支持混合架构包')
const arch = target ? (target.startsWith('aarch64') ? 'arm64' : 'x64') : process.arch
function run(version) {
  console.log(`${command === 'build' ? '桌面打包' : '桌面开发'}版本：${version}`)
  execFileSync(process.execPath, ['desktop/scripts/verify-release.mjs'], { cwd: root, stdio: 'inherit' })
  execFileSync(process.execPath, ['desktop/scripts/prepare-browser.mjs', arch], { cwd: root, stdio: 'inherit' })
  execFileSync('pnpm', ['--dir', 'frontend', 'build'], { cwd: root, stdio: 'inherit' })
  // Sign the nested CfT app before the enclosing application is assembled.
  execFileSync('/usr/bin/codesign', ['--force', '--deep', '--sign', process.env.APPLE_SIGNING_IDENTITY || '-', resolve(root, 'desktop/resources/browser/Google Chrome for Testing.app')], { stdio: 'inherit' })
  let config = 'tauri.conf.json'
  if (process.env.APPLE_SIGNING_IDENTITY) {
    const releaseConfig = JSON.parse(readFileSync(resolve(root, 'desktop/tauri.conf.json'), 'utf8'))
    releaseConfig.bundle.macOS.signingIdentity = process.env.APPLE_SIGNING_IDENTITY
    config = JSON.stringify(releaseConfig)
  }
  execFileSync('pnpx', ['@tauri-apps/cli@2.12.0', command, '--config', config, ...args], { cwd: resolve(root, 'desktop'), stdio: 'inherit' })
  if (command === 'build') {
    const profile = args.includes('--debug') ? 'debug' : 'release'
    const targetRoot = target ? resolve(root, 'desktop/target', target, profile) : resolve(root, 'desktop/target', profile)
    const app = resolve(targetRoot, 'bundle/macos/Get Jobs.app')
    execFileSync(process.execPath, ['desktop/scripts/verify-release.mjs', app], { cwd: root, stdio: 'inherit' })
    const packaged = execFileSync('/usr/bin/plutil', ['-extract', 'CFBundleShortVersionString', 'raw', '-o', '-', resolve(app, 'Contents/Info.plist')], { encoding: 'utf8' }).trim()
    if (packaged !== version) throw new Error(`安装包版本${packaged}与本轮分配版本${version}不一致`)
    console.log(`已完成桌面版本 ${version}；安装后显示新版本，数据目录保持不变。`)
  }
}
if (command === 'build') await withVersionedBuild(root, run)
else run(readVersion(root))
