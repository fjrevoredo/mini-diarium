import assert from 'node:assert/strict';
import test from 'node:test';
import {
  expectedAssetNames,
  parseTagMetadata,
  verifyArtifactNames,
  verifyDownloadedDigests,
  verifyRcRun,
} from './release-promote-verify.mjs';

const VERSION = '0.13.0';
const VALID_DIGESTS = {
  'Mini-Diarium-0.13.0-windows.exe': 'a'.repeat(64),
  'Mini-Diarium-0.13.0-windows.msi': 'b'.repeat(64),
  'Mini-Diarium-0.13.0-macos.dmg': 'c'.repeat(64),
  'Mini-Diarium-0.13.0-linux.AppImage': 'd'.repeat(64),
  'Mini-Diarium-0.13.0-linux.deb': 'e'.repeat(64),
};

const VALID_TAG_MSG = [
  'Release v0.13.0',
  '',
  'rc_run_id: 52400000001',
  ...Object.entries(VALID_DIGESTS).map(([file, hash]) => `${hash}  ${file}`),
].join('\n');

test('parseTagMetadata extracts rc_run_id and all 5 expected digests', () => {
  const parsed = parseTagMetadata(VALID_TAG_MSG, VERSION);
  assert.equal(parsed.rcRunId, '52400000001');
  assert.deepEqual(parsed.digests, VALID_DIGESTS);
  assert.equal(expectedAssetNames(VERSION).length, 5);
});

test('parseTagMetadata rejects missing rc_run_id, missing digest, or duplicate digest', () => {
  assert.throws(() => parseTagMetadata('', VERSION), /empty/);
  assert.throws(
    () => parseTagMetadata(VALID_TAG_MSG.replace('rc_run_id: 52400000001', ''), VERSION),
    /exactly one rc_run_id/,
  );
  assert.throws(
    () =>
      parseTagMetadata(
        VALID_TAG_MSG.replace(`${'c'.repeat(64)}  Mini-Diarium-0.13.0-macos.dmg`, ''),
        VERSION,
      ),
    /missing SHA-256/,
  );
  assert.throws(
    () =>
      parseTagMetadata(
        `${VALID_TAG_MSG}\n${'c'.repeat(64)}  Mini-Diarium-0.13.0-macos.dmg`,
        VERSION,
      ),
    /Duplicate SHA-256/,
  );
});

test('verifyRcRun accepts green master Release run and rejects wrong SHA, branch, workflow, or status', () => {
  const sha = '1'.repeat(40);
  const good = {
    workflowName: 'Release',
    headBranch: 'master',
    headSha: sha,
    status: 'completed',
    conclusion: 'success',
  };
  assert.equal(verifyRcRun(good, sha), true);
  assert.throws(() => verifyRcRun({ ...good, headSha: '2'.repeat(40) }, sha), /tag points to/);
  assert.throws(() => verifyRcRun({ ...good, headBranch: 'feat/test' }, sha), /expected 'master'/);
  assert.throws(() => verifyRcRun({ ...good, workflowName: 'CI' }, sha), /expected 'Release'/);
  assert.throws(() => verifyRcRun({ ...good, conclusion: 'failure' }, sha), /not green/);
  assert.throws(() => verifyRcRun({ ...good, status: 'in_progress', conclusion: null }, sha), /not green/);
});

test('verifyArtifactNames rejects unsigned Windows artifacts and missing bundles', () => {
  assert.equal(
    verifyArtifactNames([
      'release-artifacts-linux',
      'release-artifacts-macos',
      'release-artifacts-windows',
    ]),
    true,
  );
  assert.throws(
    () =>
      verifyArtifactNames([
        'release-artifacts-linux',
        'release-artifacts-macos',
        'release-artifacts-windows-unsigned',
      ]),
    /Refusing to promote unsigned Windows artifacts/,
  );
  assert.throws(
    () => verifyArtifactNames(['release-artifacts-linux', 'release-artifacts-windows']),
    /release-artifacts-macos/,
  );
});

test('verifyDownloadedDigests accepts exact match and rejects missing or mismatched SHA-256', () => {
  assert.equal(verifyDownloadedDigests(VALID_DIGESTS, { ...VALID_DIGESTS }), true);
  assert.throws(
    () =>
      verifyDownloadedDigests(VALID_DIGESTS, {
        ...VALID_DIGESTS,
        'Mini-Diarium-0.13.0-macos.dmg': 'f'.repeat(64),
      }),
    /SHA-256 mismatch/,
  );
  const missingOne = { ...VALID_DIGESTS };
  delete missingOne['Mini-Diarium-0.13.0-linux.deb'];
  assert.throws(() => verifyDownloadedDigests(VALID_DIGESTS, missingOne), /missing expected file/);
});
