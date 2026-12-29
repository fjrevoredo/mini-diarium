import assert from 'node:assert/strict';
import test from 'node:test';
import {
  expectedAssetNames,
  parseTagMetadata,
  verifyArtifactNames,
  verifyCiGreen,
  verifyPromotedDirectory,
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

const VALID_CHECKSUM_FILES = {
  'checksums-windows.txt': `${'a'.repeat(64)}  Mini-Diarium-0.13.0-windows.exe\n${'b'.repeat(64)}  Mini-Diarium-0.13.0-windows.msi\n`,
  'checksums-macos.txt': `${'c'.repeat(64)}  Mini-Diarium-0.13.0-macos.dmg\n`,
  'checksums-linux.txt': `${'d'.repeat(64)}  Mini-Diarium-0.13.0-linux.AppImage\n${'e'.repeat(64)}  Mini-Diarium-0.13.0-linux.deb\n`,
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

test('verifyRcRun enforces workflow path, event, branch, SHA, and green conclusion', () => {
  const sha = '1'.repeat(40);
  const good = {
    name: 'Release',
    path: '.github/workflows/release.yml',
    event: 'workflow_dispatch',
    head_branch: 'master',
    head_sha: sha,
    status: 'completed',
    conclusion: 'success',
  };
  assert.equal(verifyRcRun(good, sha), true);
  assert.throws(() => verifyRcRun({ ...good, head_sha: '2'.repeat(40) }, sha), /tag points to/);
  assert.throws(() => verifyRcRun({ ...good, head_branch: 'feat/test' }, sha), /expected 'master'/);
  assert.throws(() => verifyRcRun({ ...good, name: 'CI' }, sha), /expected 'Release'/);
  assert.throws(() => verifyRcRun({ ...good, path: '.github/workflows/other.yml' }, sha), /workflow path/);
  assert.throws(() => verifyRcRun({ ...good, event: 'push' }, sha), /workflow_dispatch/);
  assert.throws(() => verifyRcRun({ ...good, conclusion: 'failure' }, sha), /not green/);
  assert.throws(() => verifyRcRun({ ...good, status: 'in_progress', conclusion: null }, sha), /not green/);
});

test('verifyCiGreen requires green ci.yml on the tagged commit', () => {
  const sha = '1'.repeat(40);
  assert.equal(verifyCiGreen([{ headSha: sha, status: 'completed', conclusion: 'success' }], sha), true);
  assert.throws(() => verifyCiGreen([], sha), /not green/);
  assert.throws(
    () => verifyCiGreen([{ headSha: sha, status: 'completed', conclusion: 'failure' }], sha),
    /not green/,
  );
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

test('verifyPromotedDirectory enforces allowlist, installer digests, and checksum agreement', () => {
  const actual = {
    ...VALID_DIGESTS,
    'checksums-windows.txt': '1'.repeat(64),
    'checksums-macos.txt': '2'.repeat(64),
    'checksums-linux.txt': '3'.repeat(64),
  };
  assert.equal(
    verifyPromotedDirectory({
      expectedDigests: VALID_DIGESTS,
      actualDigests: actual,
      checksumFiles: VALID_CHECKSUM_FILES,
    }),
    true,
  );

  // Unexpected extra file rejected
  assert.throws(
    () =>
      verifyPromotedDirectory({
        expectedDigests: VALID_DIGESTS,
        actualDigests: { ...actual, 'extra.bin': '9'.repeat(64) },
        checksumFiles: VALID_CHECKSUM_FILES,
      }),
    /unexpected file/,
  );

  // Installer digest mismatch rejected
  assert.throws(
    () =>
      verifyPromotedDirectory({
        expectedDigests: VALID_DIGESTS,
        actualDigests: { ...actual, 'Mini-Diarium-0.13.0-macos.dmg': 'f'.repeat(64) },
        checksumFiles: VALID_CHECKSUM_FILES,
      }),
    /SHA-256 mismatch/,
  );

  // Checksum file disagreeing with tag digest rejected
  assert.throws(
    () =>
      verifyPromotedDirectory({
        expectedDigests: VALID_DIGESTS,
        actualDigests: actual,
        checksumFiles: {
          ...VALID_CHECKSUM_FILES,
          'checksums-macos.txt': `${'f'.repeat(64)}  Mini-Diarium-0.13.0-macos.dmg\n`,
        },
      }),
    /disagrees with tag digest/,
  );
});
