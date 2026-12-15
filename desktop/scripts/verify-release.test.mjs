import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, mkdir, writeFile, symlink, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { verifyRelease } from './verify-release.mjs'

test('ordinary configuration and static resources carry no developer database', async () => {
  assert.equal((await verifyRelease()).private_data, false)
  const root = await mkdtemp(join(tmpdir(), 'get-jobs-empty-release-'))
  try {
    await mkdir(join(root, 'Contents/Resources/frontend'), { recursive: true })
    await writeFile(join(root, 'Contents/Resources/frontend/index.html'), '<html lang="zh-CN"></html>')
    assert.equal((await verifyRelease(root)).private_data, false)
  } finally { await rm(root, { recursive: true, force: true }) }
})

test('developer SQLite, resume PDF and environment files reject a release', async () => {
  for (const name of ['jobs.sqlite3', 'private-history.db', 'private.sqlite3-wal', '.env', '.env.local', 'resume.pdf']) {
    const root = await mkdtemp(join(tmpdir(), 'get-jobs-reject-release-'))
    try {
      await writeFile(join(root, name), 'synthetic test data')
      await assert.rejects(verifyRelease(root), /私人数据/)
    } finally { await rm(root, { recursive: true, force: true }) }
  }
})

test('resource links cannot smuggle files from outside the bundle', async () => {
  const root = await mkdtemp(join(tmpdir(), 'get-jobs-link-release-'))
  try {
    const app = join(root, 'Get Jobs.app'); await mkdir(app)
    await writeFile(join(root, 'outside.txt'), 'synthetic private fixture')
    await symlink('../outside.txt', join(app, 'resource.txt'))
    await assert.rejects(verifyRelease(app), /外部文件/)
  } finally { await rm(root, { recursive: true, force: true }) }
})
