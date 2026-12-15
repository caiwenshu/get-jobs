import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync, rmSync, existsSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { tmpdir } from 'node:os'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { nextPatch, readVersion, bumpVersion, withVersionedBuild } from './version.mjs'

function fixture(t, version = '0.1.0') {
  const root = mkdtempSync(join(tmpdir(), 'get-jobs-version-test-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const files = {
    'desktop/tauri.conf.json': JSON.stringify({ productName: 'Get Jobs', version }, null, 2) + '\n',
    'frontend/package.json': JSON.stringify({ name: 'get-jobs-admin', version, dependencies: { example: '9.9.9' } }, null, 2) + '\n',
    'backend/Cargo.toml': `[package]\nname = "get-jobs"\nversion = "${version}"\n\n[dependencies]\nexample = "9.9.9"\n`,
    'desktop/Cargo.toml': `[package]\nname = "get-jobs-desktop"\nversion = "${version}"\n\n[dependencies]\nexample = "9.9.9"\n`,
    'backend/Cargo.lock': `version = 4\n\n[[package]]\nname = "get-jobs"\nversion = "${version}"\n\n[[package]]\nname = "example"\nversion = "9.9.9"\nsource = "registry+synthetic"\n`,
    'desktop/Cargo.lock': `version = 4\n\n[[package]]\nname = "get-jobs"\nversion = "${version}"\n\n[[package]]\nname = "get-jobs-desktop"\nversion = "${version}"\n\n[[package]]\nname = "example"\nversion = "9.9.9"\nsource = "registry+synthetic"\n`,
  }
  for (const [relative, content] of Object.entries(files)) {
    mkdirSync(dirname(join(root, relative)), { recursive: true })
    writeFileSync(join(root, relative), content)
  }
  return { root, files }
}

test('patch sequence preserves major/minor and rejects unstable version formats', () => {
  assert.equal(nextPatch('0.1.9'), '0.1.10')
  assert.equal(nextPatch('2.3.999'), '2.3.1000')
  for (const value of ['v0.1.0', '01.2.3', '1.2', '1.2.3-beta', '']) assert.throws(() => nextPatch(value))
})

test('one build synchronizes application, frontend, Rust packages and both lockfiles', t => {
  const { root } = fixture(t)
  assert.equal(bumpVersion(root), '0.1.1')
  assert.equal(readVersion(root), '0.1.1')
  assert.equal(JSON.parse(readFileSync(join(root, 'frontend/package.json'))).version, '0.1.1')
  for (const file of ['backend/Cargo.toml', 'desktop/Cargo.toml']) {
    const text = readFileSync(join(root, file), 'utf8')
    assert.match(text, /version = "0\.1\.1"/)
    assert.match(text, /example = "9\.9\.9"/)
  }
  for (const file of ['backend/Cargo.lock', 'desktop/Cargo.lock']) {
    const text = readFileSync(join(root, file), 'utf8')
    const locals = [...text.matchAll(/name = "get-jobs(?:-desktop)?"\nversion = "([^"]+)"/g)]
    assert(locals.length > 0)
    assert(locals.every(match => match[1] === '0.1.1'))
    assert.match(text, /name = "example"\nversion = "9\.9\.9"/)
  }
})

test('preflight finds inconsistent files before changing any other version', t => {
  const { root, files } = fixture(t)
  writeFileSync(join(root, 'backend/Cargo.lock'), files['backend/Cargo.lock'].replace('0.1.0', '0.0.9'))
  assert.throws(() => bumpVersion(root), /不一致/)
  for (const [relative, content] of Object.entries(files)) {
    if (relative !== 'backend/Cargo.lock') assert.equal(readFileSync(join(root, relative), 'utf8'), content)
  }
})

test('failed packaging keeps the allocated version; retry allocates the next patch and releases its lock', async t => {
  const { root } = fixture(t)
  await assert.rejects(withVersionedBuild(root, () => { throw new Error('synthetic package failure') }), /synthetic package failure/)
  assert.equal(readVersion(root), '0.1.1')
  assert(!existsSync(join(root, 'desktop/target/.release-build.lock')))
  await withVersionedBuild(root, version => assert.equal(version, '0.1.2'))
  assert.equal(readVersion(root), '0.1.2')
})

test('overlapping packaging cannot change the active version', async t => {
  const { root } = fixture(t)
  let finish
  const first = withVersionedBuild(root, async version => {
    assert.equal(version, '0.1.1')
    await new Promise(resolve => { finish = resolve })
  })
  try {
    await assert.rejects(withVersionedBuild(root, () => assert.fail('second build must not start')), /已有桌面打包进程/)
    assert.equal(readVersion(root), '0.1.1')
  } finally { finish(); await first }
  assert(!existsSync(join(root, 'desktop/target/.release-build.lock')))
})

test('reading the development version does not modify manifests', t => {
  const { root, files } = fixture(t)
  assert.equal(readVersion(root), '0.1.0')
  for (const [relative, content] of Object.entries(files)) assert.equal(readFileSync(join(root, relative), 'utf8'), content)
})

test('an exited build process leaves a recoverable lock', async t => {
  const { root } = fixture(t)
  const child = spawn(process.execPath, ['-e', 'process.exit(0)'], { stdio: 'ignore' })
  await once(child, 'exit')
  const lock = join(root, 'desktop/target/.release-build.lock')
  mkdirSync(dirname(lock), { recursive: true })
  writeFileSync(lock, JSON.stringify({ pid: child.pid, token: 'finished-test-process' }))
  await withVersionedBuild(root, version => assert.equal(version, '0.1.1'))
  assert(!existsSync(lock))
})
