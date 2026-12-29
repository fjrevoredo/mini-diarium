import { readFileSync } from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  workflowState,
  missingSecrets,
  adminBypass,
  trustedExecutable,
  branchSyncState,
  validateLatestChangelog,
  isReleaseCommitPush,
  RELEASE_COMMIT_SUBJECT_RE,
} from './release-lib.mjs';

test('uses the latest matching SHA and fails closed for incomplete runs', () => {
  const runs = [{ headSha: 'a', status: 'in_progress', conclusion: null }, { headSha: 'a', status: 'completed', conclusion: 'success' }];
  assert.equal(workflowState(runs, 'a'), 'not green');
  assert.equal(workflowState(runs, 'b'), 'missing');
  assert.equal(workflowState(runs, 'b', true), 'absent');
  assert.equal(workflowState([runs[1]], 'a'), 'green');
});

test('only accepts a verified admin bypass on master', () => {
  const rule = { enforcement: 'active', target: 'branch', conditions: { ref_name: { include: ['refs/heads/master'], exclude: [] } }, bypass_actors: [{ actor_type: 'RepositoryRole', actor_id: 5, bypass_mode: 'exempt' }] };
  assert.ok(adminBypass(rule, 'admin'));
  assert.ok(!adminBypass(rule, 'write'));
  assert.ok(!adminBypass({ ...rule, bypass_actors: [{ actor_type: 'RepositoryRole', actor_id: 5, bypass_mode: 'pull_request' }] }, 'admin'));
});

test('finds missing secret names in gh output', () => {
  assert.deepEqual(missingSecrets('ONE\t2026-01-01\nTWO\t2026-01-01', ['ONE', 'THREE']), ['THREE']);
});

test('only accepts a trusted absolute executable, never PATH', () => {
  const existing = process.execPath;
  assert.equal(trustedExecutable(existing, '/usr/bin/ssh'), existing);
  assert.equal(trustedExecutable(null, existing), existing);
  assert.throws(() => trustedExecutable('ssh', existing), /fully qualified absolute path/);
  assert.throws(() => trustedExecutable('./ssh', existing), /fully qualified absolute path/);
  assert.throws(() => trustedExecutable(null, 'ssh'), /fully qualified absolute path/);
  assert.throws(() => trustedExecutable(null, `${existing}\0`), /fully qualified absolute path/);
  assert.throws(() => trustedExecutable(null, '/definitely/not/a/real/ssh'), /not found/);
});

test('branchSyncState accepts in-sync and 1-commit ahead, rejects >1 ahead or divergence', () => {
  assert.deepEqual(branchSyncState('aaa', 'aaa', 0, 0), { status: 'in-sync', detail: 'aaa' });
  const ahead = branchSyncState('bbb', 'aaa', 1, 0);
  assert.equal(ahead.status, 'ahead');
  assert.match(ahead.detail, /single-commit prep\+bump/);
  assert.throws(() => branchSyncState('ccc', 'aaa', 2, 0), /2 commits ahead/);
  assert.throws(() => branchSyncState('bbb', 'aaa', 0, 1), /diverged/);
  assert.throws(() => branchSyncState('bbb', 'aaa', 1, 1), /diverged/);
  assert.throws(() => branchSyncState('', 'aaa', 0, 0), /could not be resolved/);
});

test('validateLatestChangelog accepts clean release notes and rejects template or placeholders', () => {
  const template = '<!-- template -->\n<template>\n## What\'s Changed\nREPLACE BEFORE TAGGING\n</template>\n';
  assert.equal(
    validateLatestChangelog('## What\'s Changed\n\nFaster release pipeline.\n', template),
    'valid release notes',
  );
  assert.throws(() => validateLatestChangelog('', template), /empty/);
  assert.throws(() => validateLatestChangelog('   \n\t ', template), /whitespace/);
  assert.throws(() => validateLatestChangelog(template, template), /untouched template/);
  assert.throws(
    () => validateLatestChangelog('## What\'s Changed\nREPLACE BEFORE TAGGING\n', template),
    /placeholder text/,
  );
  assert.throws(
    () => validateLatestChangelog('## What\'s Changed\n<!-- note -->\nReal notes.\n', template),
    /template markup/,
  );
  assert.throws(
    () => validateLatestChangelog('## What\'s Changed\n<template>Notes</template>\n', template),
    /template markup/,
  );
});

test('isReleaseCommitPush matches only exact release commits pushed to master', () => {
  assert.equal(
    isReleaseCommitPush({
      eventName: 'push',
      ref: 'refs/heads/master',
      commitMessage: 'chore(release): 0.13.0',
    }),
    true,
  );
  assert.equal(
    isReleaseCommitPush({
      eventName: 'push',
      ref: 'refs/heads/master',
      commitMessage: 'chore(release): 0.13.0\n\nRelease notes summary',
    }),
    true,
  );
  assert.equal(
    isReleaseCommitPush({
      eventName: 'push',
      ref: 'refs/heads/master',
      commitMessage: 'chore(release): clear latest changelog after v0.12.0',
    }),
    false,
  );
  assert.equal(
    isReleaseCommitPush({
      eventName: 'pull_request',
      ref: 'refs/heads/master',
      commitMessage: 'chore(release): 0.13.0',
    }),
    false,
  );
  assert.equal(
    isReleaseCommitPush({
      eventName: 'push',
      ref: 'refs/heads/master',
      commitMessage: 'chore(release): 0.13.0 ',
    }),
    false,
  );
  assert.equal(
    isReleaseCommitPush({
      eventName: 'push',
      ref: 'refs/heads/feat/test',
      commitMessage: 'chore(release): 0.13.0',
    }),
    false,
  );
  // Keep ci.yml's bash regex synchronized with RELEASE_COMMIT_SUBJECT_RE.
  const ciYaml = readFileSync('.github/workflows/ci.yml', 'utf8');
  assert.ok(
    ciYaml.includes('^chore\\(release\\):\\ [0-9]+\\.[0-9]+\\.[0-9]+$'),
    'ci.yml release-commit regex drifted from RELEASE_COMMIT_SUBJECT_RE',
  );
  assert.equal(RELEASE_COMMIT_SUBJECT_RE.source, '^chore\\(release\\): [0-9]+\\.[0-9]+\\.[0-9]+$');
});
