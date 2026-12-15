import { openSync, closeSync, readFileSync, writeFileSync, renameSync, unlinkSync, mkdirSync, existsSync, statSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { randomUUID } from 'node:crypto'

export function nextPatch(version) {
  const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(version)
  if (!match) throw new Error('打包版本必须是 major.minor.patch，例如 0.1.0')
  return `${match[1]}.${match[2]}.${BigInt(match[3]) + 1n}`
}

export function readVersion(root) {
  const version = JSON.parse(readFileSync(join(root, 'desktop/tauri.conf.json'), 'utf8')).version
  nextPatch(version)
  return version
}

function replaceVersion(text, pattern, current, next, label) {
  let count = 0
  const updated = text.replace(pattern, (_, prefix, value, suffix) => {
    count++
    if (value !== current) throw new Error(`${label} 版本与桌面配置不一致，请先统一版本`)
    return `${prefix}${next}${suffix}`
  })
  if (count !== 1) throw new Error(`${label} 必须包含唯一的版本字段`)
  return updated
}

function cargoPackage(text, current, next, label) {
  const start = text.indexOf('[package]')
  const end = text.indexOf('\n[', start + 1)
  if (start < 0) throw new Error(`${label} 缺少 package 定义`)
  const stop = end < 0 ? text.length : end
  const updated = replaceVersion(text.slice(start, stop), /^(version\s*=\s*")([^"\r\n]+)(")/gm, current, next, label)
  return text.slice(0, start) + updated + text.slice(stop)
}

function cargoLock(text, names, current, next, label) {
  const found = new Map(names.map(name => [name, 0]))
  const updated = text.split(/(?=^\[\[package\]\]\r?$)/m).map(block => {
    const name = /^name\s*=\s*"([^"]+)"/m.exec(block)?.[1]
    if (!found.has(name)) return block
    if (/^source\s*=/m.test(block)) throw new Error(`${label} 的 ${name} 不是本地项目包`)
    found.set(name, found.get(name) + 1)
    return replaceVersion(block, /^(version\s*=\s*")([^"\r\n]+)(")/gm, current, next, `${label}:${name}`)
  }).join('')
  if ([...found.values()].some(count => count !== 1)) throw new Error(`${label} 缺少唯一的本地项目包`)
  return updated
}

function atomicWrite(path, text) {
  const temporary = `${path}.version-${randomUUID()}.tmp`
  try {
    writeFileSync(temporary, text, { flag: 'wx', mode: statSync(path).mode & 0o777 })
    renameSync(temporary, path)
  } finally {
    if (existsSync(temporary)) unlinkSync(temporary)
  }
}

export function bumpVersion(root) {
  const current = readVersion(root), next = nextPatch(current)
  const plans = [
    ['desktop/tauri.conf.json', text => replaceVersion(text, /^(\s*"version"\s*:\s*")([^"\r\n]+)(")/gm, current, next, 'tauri.conf.json')],
    ['frontend/package.json', text => replaceVersion(text, /^(\s*"version"\s*:\s*")([^"\r\n]+)(")/gm, current, next, 'frontend/package.json')],
    ...['backend', 'desktop'].map(name => [`${name}/Cargo.toml`, text => cargoPackage(text, current, next, `${name}/Cargo.toml`)]),
    ['backend/Cargo.lock', text => cargoLock(text, ['get-jobs'], current, next, 'backend/Cargo.lock')],
    ['desktop/Cargo.lock', text => cargoLock(text, ['get-jobs', 'get-jobs-desktop'], current, next, 'desktop/Cargo.lock')],
  ].map(([relative, update]) => {
    const path = join(root, relative), before = readFileSync(path, 'utf8')
    return { path, before, after: update(before) }
  })
  // Parse and validate every file before changing any version.
  const committed = []
  try {
    for (const plan of plans) {
      if (readFileSync(plan.path, 'utf8') !== plan.before) throw new Error('版本文件在打包准备期间被修改')
      atomicWrite(plan.path, plan.after)
      committed.push(plan)
    }
  } catch (error) {
    for (const plan of committed.reverse()) atomicWrite(plan.path, plan.before)
    throw error
  }
  return next
}

export async function withVersionedBuild(root, build) {
  const path = join(root, 'desktop/target/.release-build.lock')
  mkdirSync(dirname(path), { recursive: true })
  const lease = JSON.stringify({ pid: process.pid, token: randomUUID(), started_at: new Date().toISOString() })
  let fd
  for (let attempt = 0; attempt < 3; attempt++) {
    try { fd = openSync(path, 'wx', 0o600); break }
    catch (error) {
      if (error.code !== 'EEXIST') throw error
      const previous = readFileSync(path, 'utf8')
      let owner
      try { owner = JSON.parse(previous) } catch { throw new Error('构建锁尚未就绪，请稍后重试') }
      if (!Number.isSafeInteger(owner.pid) || owner.pid <= 0) throw new Error('构建锁无效，请核对打包进程后清理')
      try { process.kill(owner.pid, 0) }
      catch (check) {
        if (check.code === 'ESRCH' && readFileSync(path, 'utf8') === previous) { unlinkSync(path); continue }
      }
      throw new Error(`已有桌面打包进程 ${owner.pid}，请等待其结束`)
    }
  }
  if (fd === undefined) throw new Error('无法获得桌面打包锁，请稍后重试')
  try {
    writeFileSync(fd, lease)
    const version = bumpVersion(root)
    // A failed build keeps its allocated version; the next invocation increments again.
    return await build(version)
  } finally {
    closeSync(fd)
    if (existsSync(path) && readFileSync(path, 'utf8') === lease) unlinkSync(path)
  }
}
