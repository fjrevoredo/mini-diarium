#!/usr/bin/env node
/**
 * Writes benchmark files to the branch gh-pages, below benchmarks/.
 *
 *   node scripts/benchmark-publish.mjs page
 *   node scripts/benchmark-publish.mjs master <result.json>
 *   node scripts/benchmark-publish.mjs release <result.json> <releases.json>
 *
 * <result.json>    output of benchmark-pair.mjs
 * <releases.json>  all pages of `gh api repos/<owner>/<repo>/releases`, as one list
 *
 * BENCHMARK_PAGES_REMOTE           Git URL with write access (required)
 * FRONTEND_JS_BYTES, FRONTEND_CSS_BYTES   sizes of the built frontend (optional, for `release`)
 *
 * Two jobs can write at the same time. A refused push starts again from the newest state.
 * Guide: benchmarks/CLAUDE.md
 */

import { execFileSync } from 'node:child_process';
import * as fs from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';
import * as lib from './benchmark-lib.mjs';
import { getGitExecutable } from './check-test-runners.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const BRANCH = 'gh-pages';
const ATTEMPTS = 5;

const readJson = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
const writeJson = (file, value) => {
  fs.mkdirSync(dirname(file), { recursive: true });
  fs.writeFileSync(file, `${JSON.stringify(value, null, 1)}\n`);
};

/** Up to 10 seconds, so that two jobs do not collide again. */
const randomWait = () => sleep(1000 + Math.random() * 9000);

/**
 * Calls `update(folder)` on the newest state of the branch, then commits and pushes.
 * Returns false when nothing changed. An error of `update` is final; a refused push is not.
 */
export async function publish({ remote, message, update, wait = randomWait }) {
  for (let attempt = 1; ; attempt++) {
    const folder = fs.mkdtempSync(join(tmpdir(), 'fenmark-pages-'));
    const git = (...args) =>
      execFileSync(getGitExecutable(), args, { cwd: folder, encoding: 'utf8' });
    try {
      git('clone', '--quiet', '--depth', '1', '--branch', BRANCH, remote, '.');
      git('config', 'core.autocrlf', 'false');
      git('config', 'user.name', 'github-actions[bot]');
      git('config', 'user.email', 'github-actions[bot]@users.noreply.github.com');
      update(join(folder, 'benchmarks'));
      git('add', '--', 'benchmarks');
      if (!git('status', '--porcelain')) return false;
      git('commit', '--quiet', '-m', message);
      try {
        git('push', '--quiet', 'origin', `HEAD:${BRANCH}`);
        return true;
      } catch (error) {
        if (attempt === ATTEMPTS) throw error;
        console.log(`[publish] The push was refused (attempt ${attempt}). Trying again.`);
      }
    } finally {
      fs.rmSync(folder, { recursive: true, force: true });
    }
    await wait(attempt);
  }
}

export const updatePage = (page) => (folder) => {
  fs.mkdirSync(folder, { recursive: true });
  fs.copyFileSync(page, join(folder, 'index.html'));
};

export const updateMaster = (measurement) => (folder) => {
  const file = join(folder, 'master.json');
  const release = Object.keys(measurement.versions).find((name) => name !== measurement.subject);
  const state = fs.existsSync(file) ? readJson(file) : null;
  writeJson(file, lib.addMasterRun(state, measurement, release));
};

export const updateRelease = (measurement, githubReleases, frontend) => (folder) => {
  const snapshot = lib.releaseSnapshot(measurement, frontend);
  const releases = join(folder, 'releases');
  const file = join(releases, `${snapshot.version}.json`);
  if (fs.existsSync(file)) {
    throw new Error(`${snapshot.version} already has a snapshot. Snapshots are permanent.`);
  }
  writeJson(file, snapshot);
  const versions = fs
    .readdirSync(releases)
    .map((name) => /^(v\d+\.\d+\.\d+)\.json$/.exec(name)?.[1])
    .filter(Boolean)
    .sort(lib.compareVersions);
  writeJson(join(releases, 'index.json'), { schema: lib.SCHEMA, versions });
  writeJson(join(folder, 'sizes.json'), lib.sizesFile(githubReleases));
};

function frontendSizes(env) {
  const [js, css] = [env.FRONTEND_JS_BYTES, env.FRONTEND_CSS_BYTES].map((text) =>
    lib.parseBytes(text),
  );
  return js === null && css === null ? null : { js, css };
}

async function main([command, result, releases], env) {
  const remote = env.BENCHMARK_PAGES_REMOTE;
  if (!remote) throw new Error('BENCHMARK_PAGES_REMOTE is not set');
  const jobs = {
    page: () => ({
      message: 'chore(benchmarks): update the report page',
      update: updatePage(join(root, 'benchmarks', 'index.html')),
    }),
    master: () => {
      const measurement = readJson(result);
      const { commit } = measurement.versions[measurement.subject];
      return {
        message: `chore(benchmarks): add the result of ${commit.slice(0, 8)}`,
        update: updateMaster(measurement),
      };
    },
    release: () => {
      const measurement = readJson(result);
      return {
        message: `chore(benchmarks): add the snapshot of ${measurement.subject}`,
        update: updateRelease(measurement, readJson(releases), frontendSizes(env)),
      };
    },
  };
  if (!Object.hasOwn(jobs, command ?? '')) throw new Error('Use: page, master or release');
  const changed = await publish({ remote, ...jobs[command]() });
  console.log(changed ? '[publish] Published.' : '[publish] Nothing changed.');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    await main(process.argv.slice(2), process.env);
  } catch (error) {
    console.error(`[publish] ${error.message}`);
    process.exitCode = 1;
  }
}
