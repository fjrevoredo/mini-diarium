import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { isAbsolute } from 'node:path';

export function run(command, args, options = {}) {
  return execFileSync(command, args, { encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe'], maxBuffer: 32 * 1024 * 1024, ...options }).trim();
}

/**
 * Selects a trusted executable by absolute path. Never searches the caller's
 * PATH: a writable PATH entry could substitute a different binary. A
 * nonstandard installation must pass an explicit override.
 */
export function trustedExecutable(override, defaultPath) {
  const executable = override ?? defaultPath;
  if (typeof executable !== 'string' || executable.includes('\0') || !isAbsolute(executable)) {
    throw new Error('trusted executable must be a fully qualified absolute path');
  }
  if (!existsSync(executable)) {
    throw new Error(`trusted executable not found at ${executable}`);
  }
  return executable;
}

export function json(command, args) {
  return JSON.parse(run(command, args));
}

export function unreleased(changelog) {
  const versions = changelog.split(/^# Versions\s*$/m)[1];
  const first = versions?.match(/^## \[[^\]]+\].*$/m);
  if (!first) return null;
  const match = versions.slice(first.index).match(/^## \[([^\]]+)\] - Unreleased[^\S\r\n]*\r?\n([\s\S]*?)(?=^## \[|(?![\s\S]))/m);
  return match ? { version: match[1], body: match[2].trim() } : null;
}

export function report(results, asJson) {
  if (asJson) console.log(JSON.stringify(results, null, 2));
  else for (const item of results) console.log(`${item.ok ? 'PASS' : 'FAIL'} ${item.name}: ${item.detail}`);
  if (results.some((item) => !item.ok)) process.exitCode = 1;
}

export function workflowState(runs, sha, optional = false) {
  const found = runs.find((run) => run.headSha === sha);
  if (!found) return optional ? 'absent' : 'missing';
  return found.status === 'completed' && found.conclusion === 'success' ? 'green' : 'not green';
}

export function missingSecrets(output, required) {
  const names = output.split('\n').map((line) => line.split(/\s+/)[0]);
  return required.filter((name) => !names.includes(name));
}

export function adminBypass(rule, permission) {
  const refs = rule.conditions?.ref_name;
  return rule.enforcement === 'active' && rule.target === 'branch' &&
    refs?.include?.includes('refs/heads/master') && !refs.exclude?.includes('refs/heads/master') &&
    permission === 'admin' && rule.bypass_actors?.some((actor) => actor.actor_type === 'RepositoryRole' && actor.actor_id === 5 && actor.bypass_mode !== 'pull_request');
}

/**
 * Checks whether local master is safe to push in a single-commit prep+bump flow.
 * Allows local HEAD to equal origin/master OR be at most 1 commit ahead of
 * origin/master (with 0 commits behind), failing closed on divergence or >1 commit ahead.
 */
export function branchSyncState(localHead, remoteHead, aheadCount, behindCount) {
  if (!localHead || !remoteHead) {
    throw new Error('HEAD or remote master SHA could not be resolved');
  }
  if (behindCount > 0) {
    throw new Error('remote master has diverged; pull or rebase before releasing');
  }
  if (localHead === remoteHead && aheadCount === 0) {
    return { status: 'in-sync', detail: localHead };
  }
  if (aheadCount === 1) {
    return {
      status: 'ahead',
      detail: `${localHead} (1 local commit ahead of origin/master ${remoteHead}; single-commit prep+bump ready)`,
    };
  }
  throw new Error(
    `local master is ${aheadCount} commits ahead of origin/master; combine prep+bump into a single commit or push first`,
  );
}

/**
 * Validates latest-changelog.md before pushing the release commit so placeholder
 * or untouched template errors fail fast before the parallel CI/RC wave.
 */
export function validateLatestChangelog(content, templateContent) {
  if (typeof content !== 'string' || content.length === 0) {
    throw new Error('latest-changelog.md is empty');
  }
  if (!/\S/.test(content)) {
    throw new Error('latest-changelog.md only contains whitespace');
  }
  if (typeof templateContent !== 'string' || templateContent.length === 0) {
    throw new Error('latest-changelog.template.md is missing or empty');
  }
  if (content.replaceAll('\r\n', '\n') === templateContent.replaceAll('\r\n', '\n')) {
    throw new Error('latest-changelog.md still matches the untouched template');
  }
  if (content.includes('REPLACE BEFORE TAGGING')) {
    throw new Error('latest-changelog.md still contains placeholder text');
  }
  if (/<!--|<template>/.test(content)) {
    throw new Error('latest-changelog.md still contains template markup');
  }
  return 'valid release notes';
}

export const RELEASE_COMMIT_SUBJECT_RE = /^chore\(release\): [0-9]+\.[0-9]+\.[0-9]+$/;

/**
 * Mirrors ci.yml's exact release-commit detection: matches only a push to
 * refs/heads/master whose commit subject is `chore(release): X.Y.Z` (no trailing space).
 */
export function isReleaseCommitPush({ eventName, ref, commitMessage }) {
  if (eventName !== 'push' || ref !== 'refs/heads/master') return false;
  if (typeof commitMessage !== 'string') return false;
  const subject = commitMessage.split(/\r?\n/, 1)[0].replace(/\r$/, '');
  return RELEASE_COMMIT_SUBJECT_RE.test(subject);
}
