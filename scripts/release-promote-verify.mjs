#!/usr/bin/env node
/**
 * Verifies RC provenance, green CI, release notes, allowed files, and SHA-256
 * digests before release-promote.yml publishes a GitHub Release from an
 * annotated tag vX.Y.Z.
 *
 * Expected annotated tag message format:
 *   rc_run_id: 12345678901
 *   <64-hex>  Mini-Diarium-X.Y.Z-windows.exe
 *   <64-hex>  Mini-Diarium-X.Y.Z-windows.msi
 *   <64-hex>  Mini-Diarium-X.Y.Z-macos.dmg
 *   <64-hex>  Mini-Diarium-X.Y.Z-linux.AppImage
 *   <64-hex>  Mini-Diarium-X.Y.Z-linux.deb
 *
 * Usage:
 *   node scripts/release-promote-verify.mjs \
 *     --tag vX.Y.Z --tag-sha <40-hex> --tag-message-file <path> \
 *     --notes-file <path> --template-file <path> \
 *     --out-dir <dir> --repo <owner/repo> [--github-output <path>]
 */

import { createHash } from 'node:crypto';
import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { json, run, validateLatestChangelog, workflowState } from './release-lib.mjs';

export const EXPECTED_CHECKSUM_FILES = [
  'checksums-linux.txt',
  'checksums-macos.txt',
  'checksums-windows.txt',
];

export function expectedAssetNames(version) {
  if (!/^\d+\.\d+\.\d+$/.test(version ?? '')) {
    throw new Error(`Invalid release version: ${version}`);
  }
  return [
    `Mini-Diarium-${version}-windows.exe`,
    `Mini-Diarium-${version}-windows.msi`,
    `Mini-Diarium-${version}-macos.dmg`,
    `Mini-Diarium-${version}-linux.AppImage`,
    `Mini-Diarium-${version}-linux.deb`,
  ];
}

/**
 * Parses rc_run_id and the 5 expected SHA-256 digests from an annotated tag message.
 */
export function parseTagMetadata(tagMessage, version) {
  if (typeof tagMessage !== 'string' || !tagMessage.trim()) {
    throw new Error('Annotated tag message is empty; rc_run_id and 5 SHA-256 digests are required');
  }
  const runIdRe = /^rc_run_id\s*[:=]\s*(\d+)$/;
  const digestRe = /^([a-f0-9]{64})\s+\*?(\S+)$/i;
  const runIds = [];
  const expected = expectedAssetNames(version);
  const expectedSet = new Set(expected);
  const digests = new Map();

  for (const rawLine of tagMessage.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const runMatch = runIdRe.exec(line);
    if (runMatch) {
      runIds.push(runMatch[1]);
      continue;
    }
    const match = digestRe.exec(line);
    if (!match) continue;
    const hash = match[1].toLowerCase();
    const file = match[2];
    if (!expectedSet.has(file)) continue;
    if (digests.has(file)) {
      throw new Error(`Duplicate SHA-256 entry in tag message for ${file}`);
    }
    digests.set(file, hash);
  }

  if (runIds.length !== 1) {
    throw new Error(
      `Annotated tag message must contain exactly one rc_run_id line (found ${runIds.length})`,
    );
  }
  const rcRunId = runIds[0];

  const missing = expected.filter((name) => !digests.has(name));
  if (missing.length > 0) {
    throw new Error(`Annotated tag message is missing SHA-256 digest(s) for: ${missing.join(', ')}`);
  }

  return { rcRunId, digests: Object.fromEntries(digests) };
}

/**
 * Verifies the RC workflow run belongs to `.github/workflows/release.yml` (`Release`),
 * ran via `workflow_dispatch` on `master`, succeeded, and built `expectedSha`.
 */
export function verifyRcRun(runInfo, expectedSha) {
  if (!runInfo || typeof runInfo !== 'object') {
    throw new Error('RC workflow run metadata is missing');
  }
  const workflowName = runInfo.workflowName ?? runInfo.name;
  if (workflowName !== 'Release') {
    throw new Error(`RC run belongs to workflow '${workflowName}', expected 'Release'`);
  }
  if (runInfo.path !== '.github/workflows/release.yml') {
    throw new Error(
      `RC run workflow path is '${runInfo.path ?? 'unknown'}', expected '.github/workflows/release.yml'`,
    );
  }
  if (runInfo.event !== 'workflow_dispatch') {
    throw new Error(
      `RC run event is '${runInfo.event ?? 'unknown'}', expected 'workflow_dispatch'`,
    );
  }
  const branch = runInfo.headBranch ?? runInfo.head_branch;
  if (branch !== 'master') {
    throw new Error(`RC run executed on branch '${branch}', expected 'master'`);
  }
  if (runInfo.status !== 'completed' || runInfo.conclusion !== 'success') {
    throw new Error(
      `RC run is not green (status=${runInfo.status ?? 'unknown'}, conclusion=${runInfo.conclusion ?? 'unknown'})`,
    );
  }
  const headSha = runInfo.headSha ?? runInfo.head_sha;
  if (!headSha || headSha !== expectedSha) {
    throw new Error(`RC run built commit ${headSha ?? 'unknown'}, but tag points to ${expectedSha}`);
  }
  return true;
}

/**
 * Verifies that `ci.yml` succeeded on `expectedSha` (push to master).
 */
export function verifyCiGreen(ciRuns, expectedSha) {
  const state = workflowState(ciRuns, expectedSha, false);
  if (state !== 'green') {
    throw new Error(`CI workflow (ci.yml) for ${expectedSha} is not green (state: ${state})`);
  }
  return true;
}

/**
 * Verifies the RC run uploaded all three promotable artifact bundles, explicitly
 * rejecting unsigned Windows artifacts.
 */
export function verifyArtifactNames(names) {
  if (!Array.isArray(names)) {
    throw new Error('Artifact list is missing');
  }
  const set = new Set(names);
  if (!set.has('release-artifacts-windows')) {
    if (set.has('release-artifacts-windows-unsigned')) {
      throw new Error(
        'Refusing to promote unsigned Windows artifacts (found release-artifacts-windows-unsigned, missing signed release-artifacts-windows)',
      );
    }
    throw new Error('Missing required signed artifact bundle: release-artifacts-windows');
  }
  for (const required of ['release-artifacts-linux', 'release-artifacts-macos']) {
    if (!set.has(required)) {
      throw new Error(`Missing required artifact bundle: ${required}`);
    }
  }
  return true;
}

function verifyChecksumFileContent(checksumName, content, expectedDigests, seenInChecksums) {
  const checksumLineRe = /^([a-f0-9]{64})\s+\*?(\S+)$/i;
  const lines = String(content)
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (lines.length === 0) {
    throw new Error(`Checksum file ${checksumName} is empty`);
  }
  for (const line of lines) {
    const match = checksumLineRe.exec(line);
    if (!match) {
      throw new Error(`Malformed line in ${checksumName}: ${line}`);
    }
    const [, hash, file] = match;
    if (!(file in expectedDigests)) {
      throw new Error(`Unexpected file '${file}' listed in ${checksumName}`);
    }
    if (hash.toLowerCase() !== expectedDigests[file].toLowerCase()) {
      throw new Error(`Checksum file ${checksumName} disagrees with tag digest for ${file}`);
    }
    seenInChecksums.add(file);
  }
}

/**
 * Verifies that promoted-artifacts contains ONLY the 5 expected installers and 3
 * checksum files, that every installer matches its tag-recorded SHA-256 digest,
 * and that every entry in the 3 checksum files agrees with the tag digests.
 */
export function verifyPromotedDirectory({ expectedDigests, actualDigests, checksumFiles }) {
  const expectedInstallers = Object.keys(expectedDigests);
  const allowed = new Set([...expectedInstallers, ...EXPECTED_CHECKSUM_FILES]);

  const unexpected = Object.keys(actualDigests).filter((name) => !allowed.has(name));
  if (unexpected.length > 0) {
    throw new Error(`Refusing to publish unexpected file(s): ${unexpected.join(', ')}`);
  }

  for (const checksumName of EXPECTED_CHECKSUM_FILES) {
    if (!(checksumName in checksumFiles)) {
      throw new Error(`Downloaded RC artifacts are missing checksum file: ${checksumName}`);
    }
  }

  for (const [file, expectedHash] of Object.entries(expectedDigests)) {
    const actualHash = actualDigests[file];
    if (!actualHash) {
      throw new Error(`Downloaded RC artifacts are missing expected file: ${file}`);
    }
    if (actualHash.toLowerCase() !== expectedHash.toLowerCase()) {
      throw new Error(
        `SHA-256 mismatch for ${file}: tag recorded ${expectedHash}, downloaded artifact has ${actualHash}`,
      );
    }
  }

  const seenInChecksums = new Set();
  for (const [checksumName, content] of Object.entries(checksumFiles)) {
    verifyChecksumFileContent(checksumName, content, expectedDigests, seenInChecksums);
  }

  const missingInChecksums = expectedInstallers.filter((file) => !seenInChecksums.has(file));
  if (missingInChecksums.length > 0) {
    throw new Error(`Checksum files are missing entry for: ${missingInChecksums.join(', ')}`);
  }

  return true;
}

function sha256File(filePath) {
  const hash = createHash('sha256');
  hash.update(readFileSync(filePath));
  return hash.digest('hex');
}

function parseCliArgs(argv) {
  const map = new Map();
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i].startsWith('--')) {
      map.set(argv[i], argv[i + 1]);
      i += 1;
    }
  }
  return map;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const opts = parseCliArgs(process.argv.slice(2));
  const tag = opts.get('--tag');
  const tagSha = opts.get('--tag-sha');
  const tagMessageFile = opts.get('--tag-message-file');
  const notesFile = opts.get('--notes-file');
  const templateFile = opts.get('--template-file');
  const outDir = opts.get('--out-dir');
  const repo = opts.get('--repo');
  const githubOutput = opts.get('--github-output');

  if (!tag || !/^v\d+\.\d+\.\d+$/.test(tag)) {
    throw new Error(`Valid release tag vX.Y.Z is required, got '${tag}'`);
  }
  if (!tagSha || !/^[a-f0-9]{40}$/i.test(tagSha)) {
    throw new Error(`Full 40-char commit SHA is required, got '${tagSha}'`);
  }
  if (!tagMessageFile || !existsSync(tagMessageFile)) {
    throw new Error(`Tag message file not found: ${tagMessageFile}`);
  }
  if (!notesFile || !existsSync(notesFile)) {
    throw new Error(`Release notes file not found: ${notesFile}`);
  }
  if (!templateFile || !existsSync(templateFile)) {
    throw new Error(`Release notes template file not found: ${templateFile}`);
  }
  if (!outDir || !repo) {
    throw new Error('--out-dir and --repo are required');
  }

  validateLatestChangelog(readFileSync(notesFile, 'utf8'), readFileSync(templateFile, 'utf8'));

  const version = tag.slice(1);
  const tagMessage = readFileSync(tagMessageFile, 'utf8');
  const { rcRunId, digests } = parseTagMetadata(tagMessage, version);

  const runInfo = json('gh', ['api', `repos/${repo}/actions/runs/${rcRunId}`]);
  verifyRcRun(runInfo, tagSha);

  const ciRuns = json('gh', [
    'run',
    'list',
    '--repo',
    repo,
    '--workflow',
    'ci.yml',
    '--event',
    'push',
    '--commit',
    tagSha,
    '--limit',
    '100',
    '--json',
    'headSha,status,conclusion,databaseId',
  ]);
  verifyCiGreen(ciRuns, tagSha);

  const artifactsResp = json('gh', [
    'api',
    '--paginate',
    `repos/${repo}/actions/runs/${rcRunId}/artifacts`,
    '--slurp',
  ]);
  const artifactNames = artifactsResp
    .flatMap((page) => page.artifacts ?? [])
    .filter((a) => !a.expired)
    .map((a) => a.name);
  verifyArtifactNames(artifactNames);

  mkdirSync(outDir, { recursive: true });
  for (const name of ['release-artifacts-linux', 'release-artifacts-macos', 'release-artifacts-windows']) {
    run('gh', ['run', 'download', rcRunId, '--repo', repo, '--name', name, '--dir', outDir]);
  }

  const actualDigests = {};
  const checksumFiles = {};
  for (const entry of readdirSync(outDir)) {
    const full = join(outDir, entry);
    if (!statSync(full).isFile()) {
      throw new Error(`Refusing to publish unexpected directory in RC artifacts: ${entry}`);
    }
    actualDigests[entry] = sha256File(full);
    if (EXPECTED_CHECKSUM_FILES.includes(entry)) {
      checksumFiles[entry] = readFileSync(full, 'utf8');
    }
  }
  verifyPromotedDirectory({ expectedDigests: digests, actualDigests, checksumFiles });

  console.log(
    `Verified RC run ${rcRunId}, green CI, release notes, allowlisted files, and all 5 installer SHA-256 digests for ${tag} (${tagSha}).`,
  );
  if (githubOutput) {
    appendFileSync(githubOutput, `rc_run_id=${rcRunId}\nversion=${version}\n`);
  }
}
