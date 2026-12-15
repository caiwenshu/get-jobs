// Read-only build check. A distributable app must never carry a developer database.
import { lstat, readdir, readFile, realpath } from 'node:fs/promises'
import { dirname, join, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { pathToFileURL } from 'node:url'

export async function verifyRelease(appPath) {
  const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
  const config = JSON.parse(await readFile(join(root, 'desktop/tauri.conf.json'), 'utf8'))
  const allowed = new Map([
    ['../frontend/dist/', 'frontend/'], ['resources/browser/', 'browser/'],
    ['resources/browser-manifest.json', 'browser-manifest.json'],
  ])
  const resources = Object.entries(config.bundle.resources)
  if (resources.length !== allowed.size || resources.some(([source, target]) => allowed.get(source) !== target)) {
    throw new Error('安装包资源清单发生变化，必须确认没有加入开发者私人数据')
  }
  const schema = await readFile(join(root, 'backend/sql/get_jobs_sqlite.sql'), 'utf8')
  if (/^\s*(?:INSERT|REPLACE|ATTACH|UPDATE|DELETE)\b/im.test(schema)) throw new Error('普通首启 schema 不允许预置业务记录')
  if (!appPath) return { checked: 'configuration', private_data: false }
  const bundle = await realpath(resolve(appPath))
  const visited = new Set()
  let files = 0
  async function walk(path) {
    const name = path.split(sep).at(-1)
    if (/^(?:\.env(?:\..*)?|jobs\.sqlite3(?:-.*)?|developer-source\.manifest\.json)$/i.test(name) || /\.(?:sqlite3?|db|sql|pdf)(?:-(?:wal|shm|journal))?$/i.test(name)) {
      throw new Error(`安装包包含疑似私人数据：${relative(bundle, path)}`)
    }
    const stat = await lstat(path)
    if (stat.isSymbolicLink()) {
      const target = await realpath(path)
      const suffix = relative(bundle, target)
      if (suffix.startsWith(`..${sep}`) || suffix === '..') throw new Error('安装包存在指向外部文件的链接')
      return walk(target)
    }
    const actual = await realpath(path)
    if (visited.has(actual)) return
    visited.add(actual)
    if (stat.isDirectory()) { for (const entry of await readdir(path)) await walk(join(path, entry)) }
    else files++
  }
  await walk(bundle)
  return { checked: 'app', files, private_data: false }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  console.log(JSON.stringify(await verifyRelease(process.argv[2])))
}
