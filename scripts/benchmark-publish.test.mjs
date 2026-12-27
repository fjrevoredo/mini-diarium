import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import * as fs from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { publish, updateMaster, updatePage, updateRelease } from './benchmark-publish.mjs';

const wait = async () => {};
const info = { commit: 'b'.repeat(40), date: 'd', rust: 'r' };
const measurement = (subject) => ({
  schema: 1,
  subject,
  measuredAt: 'm',
  runner: { cpu: 'c' },
  versions: { [subject]: info, 'v0.11.0': info },
  metrics: {},
});

/** A bare repository with the branch gh-pages, and a function that reads its files. */
function pages(t) {
  const folder = fs.mkdtempSync(join(tmpdir(), 'fenmark-publish-test-'));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  const git = (...args) => execFileSync('git', args, { cwd: folder, encoding: 'utf8' });
  git('init', '--quiet', '--bare', '--initial-branch=gh-pages');
  const identity = ['-c', 'user.name=t', '-c', 'user.email=t@example.com'];
  const tree = execFileSync('git', ['mktree'], { cwd: folder, input: '', encoding: 'utf8' }).trim();
  const commit = git(...identity, 'commit-tree', tree, '-m', 'start').trim();
  git('update-ref', 'refs/heads/gh-pages', commit);
  const read = (file) => git('show', `gh-pages:benchmarks/${file}`);
  return { remote: folder, read, commits: () => Number(git('rev-list', '--count', 'gh-pages')) };
}

test('normal write: snapshot, index and sizes', async (t) => {
  const { remote, read } = pages(t);
  const releases = [{ tag_name: 'v0.10.0', assets: [{ name: 'app', size: 3 }] }];
  for (const tag of ['v0.10.0', 'v0.9.0']) {
    const update = updateRelease(measurement(tag), releases, null);
    assert.equal(await publish({ remote, message: tag, update, wait }), true);
  }
  assert.equal(JSON.parse(read('releases/v0.9.0.json')).version, 'v0.9.0');
  assert.deepEqual(JSON.parse(read('releases/index.json')).versions, ['v0.9.0', 'v0.10.0']);
  assert.deepEqual(JSON.parse(read('sizes.json')).releases, { 'v0.10.0': { app: 3 } });
});

test('refused push: the second attempt keeps the result of the other job', async (t) => {
  const { remote, read, commits } = pages(t);
  let calls = 0;
  const add = updateMaster({ ...measurement('master'), measuredAt: 'mine' });
  // The other job pushes after this job read the branch. `update` cannot wait, so the race is
  // made by hand: a commit goes into the remote between the clone and the push.
  const other = () => {
    const folder = fs.mkdtempSync(join(tmpdir(), 'fenmark-publish-other-'));
    const git = (...args) => execFileSync('git', args, { cwd: folder });
    git('clone', '--quiet', '--branch', 'gh-pages', remote, '.');
    updateMaster({ ...measurement('master'), measuredAt: 'other' })(join(folder, 'benchmarks'));
    git('add', '.');
    git('-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '--quiet', '-m', 'other');
    git('push', '--quiet', 'origin', 'gh-pages');
    fs.rmSync(folder, { recursive: true, force: true });
  };
  const update = (folder) => {
    if (++calls === 1) other();
    add(folder);
  };
  assert.equal(await publish({ remote, message: 'mine', update, wait }), true);
  assert.equal(calls, 2);
  assert.equal(commits(), 3);
  assert.deepEqual(
    JSON.parse(read('master.json')).runs.map((run) => run.measuredAt),
    ['other', 'mine'],
  );
});

test('existing release file: it is never replaced', async (t) => {
  const { remote, read, commits } = pages(t);
  const job = (time) => ({
    remote,
    message: 'x',
    update: updateRelease({ ...measurement('v0.10.0'), measuredAt: time }, [], null),
    wait,
  });
  await publish(job('first'));
  await assert.rejects(publish(job('second')), /already has a snapshot/);
  assert.equal(JSON.parse(read('releases/v0.10.0.json')).measuredAt, 'first');
  assert.equal(commits(), 2);
});

test('page: it is copied, and an equal page makes no commit', async (t) => {
  const { remote, read, commits } = pages(t);
  const page = join(remote, 'page.html');
  fs.writeFileSync(page, '<p>page</p>\n');
  const job = { remote, message: 'page', update: updatePage(page), wait };
  assert.equal(await publish(job), true);
  assert.equal(await publish(job), false);
  assert.equal(read('index.html'), '<p>page</p>\n');
  assert.equal(commits(), 2);
});
