#!/usr/bin/env node
/**
 * Measures two or three versions of the core on this machine, in turns, and writes one JSON file.
 *
 *   node scripts/benchmark-pair.mjs --release v0.11.0 --out result.json
 *   node scripts/benchmark-pair.mjs --subject master=HEAD --against latest --out result.json
 *   node scripts/benchmark-pair.mjs --subject a=v0.11.0 --against b=v0.11.0 --out result.json
 *
 * --release <tag>            the tag, the release before it and the anchor
 * --subject <name>=<ref>     the version to judge; it needs --against
 * --against <name>=<ref>     a version to compare with, or `latest`. Can be repeated
 * --out <file>               result file. It is written only when every result is complete
 * --alerts <file>            text for a comment. Written only when there is an alert
 *
 * FENMARK_BENCH_DIR: folder for the test journals. On Linux, /dev/shm avoids the disk noise.
 * Guide: benchmarks/AGENTS.md
 */

import { execFile, execFileSync, spawnSync } from 'node:child_process';
import * as fs from 'node:fs';
import { cpus, homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs, promisify } from 'node:util';
import * as lib from './benchmark-lib.mjs';
import { getGitExecutable } from './check-test-runners.mjs';
import { trustedExecutable } from './release-lib.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const git = (...args) =>
  execFileSync(getGitExecutable(), args, { cwd: root, encoding: 'utf8' }).trim();
const log = (text) => console.log(`[bench] ${text}`);

/** Programs by absolute path, so that an entry in PATH cannot replace them. */
function systemTar(env = process.env) {
  const windowsTar = join(env.SystemRoot ?? 'C:\\Windows', 'System32', 'tar.exe');
  return trustedExecutable(undefined, process.platform === 'win32' ? windowsTar : '/usr/bin/tar');
}

function rustTool(name, env = process.env) {
  const file = process.platform === 'win32' ? `${name}.exe` : name;
  return trustedExecutable(
    undefined,
    join(env.CARGO_HOME ?? join(homedir(), '.cargo'), 'bin', file),
  );
}

function chooseVersions(options) {
  const tags = git('tag', '--list', 'v*').split(/\r?\n/);
  if (options.release) {
    const { previous, versions } = lib.releaseVersions(options.release, tags);
    return { previous, versions: versions.map((tag) => ({ name: tag, ref: `refs/tags/${tag}` })) };
  }
  const latest = lib.previousRelease('v999999.0.0', tags);
  const versions = [options.subject, ...(options.against ?? [])].map((text) => {
    if (text === 'latest') return { name: latest, ref: `refs/tags/${latest}` };
    const match = /^([\w.-]+)=(.+)$/.exec(text ?? '');
    if (!match) throw new Error(`Expected <name>=<ref>, found ${text}`);
    return { name: match[1], ref: match[2] };
  });
  if (versions.length < 2 || new Set(versions.map(({ name }) => name)).size !== versions.length) {
    throw new Error('Two or more versions with different names are necessary');
  }
  return { versions };
}

/** Extracts one version and puts the current benchmark crate into it. */
function prepare({ name, ref }, work) {
  const commit = git('rev-parse', '--verify', `${ref}^{commit}`);
  const folder = join(work, name);
  const archive = join(work, `${name}.tar`);
  fs.mkdirSync(folder);
  // In v0.11.0 and older, and in some later commits, these are symbolic links, which tar on Windows
  // cannot create. The build ignores the files.
  const files = ['.', ':(exclude,glob)**/AGENTS.md'];
  git('archive', '--format=tar', '-o', archive, commit, '--', ...files);
  execFileSync(systemTar(), ['-xf', archive], { cwd: folder });
  fs.rmSync(archive);

  const crate = join(folder, 'crates', 'fenmark-bench');
  fs.rmSync(crate, { recursive: true, force: true });
  fs.cpSync(join(root, 'crates', 'fenmark-bench'), crate, { recursive: true });

  // The source decides the adapter, because a name such as `master` says nothing about the API.
  const manifest = fs.readFileSync(join(folder, 'src-tauri', 'Cargo.toml'), 'utf8');
  const sourceVersion = `v${/^version = "([^"]+)"/m.exec(manifest)[1]}`;
  const rust = execFileSync(rustTool('rustc'), ['--version'], {
    cwd: folder,
    encoding: 'utf8',
  }).trim();
  const date = git('show', '-s', '--format=%cI', commit);
  return { name, folder, sourceVersion, info: { commit, date, rust } };
}

/** Builds the benchmarks with the lock file, toolchain and release settings of the version. */
async function build(version) {
  const lockFile = join(version.folder, 'Cargo.lock');
  const lockBefore = fs.readFileSync(lockFile, 'utf8');
  const { features } = lib.adapterFor(version.sourceVersion);
  const args = ['bench', '-p', 'fenmark-bench', '--no-run', '--message-format=json'];
  if (features.length) args.push('--features', features.join(','));
  const rootToml = fs.existsSync(join(version.folder, 'Cargo.toml'))
    ? fs.readFileSync(join(version.folder, 'Cargo.toml'), 'utf8')
    : '';
  const appToml = fs.existsSync(join(version.folder, 'src-tauri', 'Cargo.toml'))
    ? fs.readFileSync(join(version.folder, 'src-tauri', 'Cargo.toml'), 'utf8')
    : '';
  const benchLto = lib.releaseLtoMode(rootToml, appToml);
  const { stdout } = await promisify(execFile)(rustTool('cargo'), args, {
    cwd: version.folder,
    maxBuffer: 256 * 1024 * 1024,
    env: {
      ...process.env,
      // Older versions (such as anchor v0.11.0) have [profile.bench] lto = "thin" while
      // shipping with [profile.release] lto = true. Derive per-version from its release profile.
      CARGO_PROFILE_BENCH_LTO: benchLto,
      CARGO_TARGET_DIR: join(version.folder, 'target'),
    },
  });
  lib.checkLockFile(lockBefore, fs.readFileSync(lockFile, 'utf8'));
  const program = stdout
    .split(/\r?\n/)
    .filter((line) => line.startsWith('{'))
    .map((line) => JSON.parse(line))
    .find((message) => message.target?.name === 'suite' && message.executable)?.executable;
  if (!program) throw new Error(`${version.name}: cargo did not report the benchmark program`);
  const list = execFileSync(program, ['--bench', '--list'], { encoding: 'utf8' });
  lib.checkList(version.sourceVersion, lib.parseList(list));
  return { ...version, program, names: lib.metricNames(version.sourceVersion) };
}

/** Runs one benchmark one time, in its own process and with its own result folder. */
function measure(version, name, work) {
  const results = fs.mkdtempSync(join(work, 'criterion-'));
  try {
    const run = spawnSync(version.program, ['--bench', '--exact', name], {
      cwd: version.folder,
      encoding: 'utf8',
      env: { ...process.env, CRITERION_HOME: results },
    });
    if (run.status !== 0) {
      throw new Error(
        `${version.name} ${name} failed (${run.status ?? run.signal}):\n${run.stderr}`,
      );
    }
    const files = fs
      .readdirSync(results, { recursive: true })
      .filter((file) => /[\\/]new[\\/]benchmark\.json$/.test(file));
    if (files.length !== 1) {
      throw new Error(`${version.name} ${name}: expected 1 result, found ${files.length}`);
    }
    const folder = dirname(join(results, files[0]));
    const read = (file) => fs.readFileSync(join(folder, file), 'utf8');
    return lib.readResult(name, read('benchmark.json'), read('estimates.json'));
  } finally {
    fs.rmSync(results, { recursive: true, force: true });
  }
}

function compare(name, versions, work) {
  const byName = new Map(versions.map((version) => [version.name, version]));
  const names = [...byName.keys()];
  const passes = lib
    .passOrders(names)
    .map((order) =>
      Object.fromEntries(order.map((key) => [key, measure(byName.get(key), name, work)])),
    );
  return lib.compareMetric(name, names, passes);
}

function measureAll(versions, work) {
  const [subject] = versions;
  const metrics = {};
  for (const name of subject.names) {
    const supported = versions.filter((version) => version.names.includes(name));
    let result = compare(name, supported, work);
    if (result.noisy) {
      const second = compare(name, supported, work);
      if (lib.maxSpread(second) < lib.maxSpread(result)) result = second;
    }
    metrics[name] = result;
    const ratios = Object.entries(result.ratios).map(([other, { median }]) => `${median}/${other}`);
    const time = lib.formatTime(result.values[subject.name].median);
    log(`${name}: ${time} ${ratios.join(' ')}${result.noisy ? ' (noisy)' : ''}`);
  }
  return metrics;
}

function describeRunner() {
  let [cpu, flags] = [cpus()[0]?.model.trim() ?? 'unknown', ''];
  if (fs.existsSync('/proc/cpuinfo')) {
    const text = fs.readFileSync('/proc/cpuinfo', 'utf8');
    cpu = /^model name\s*: (.+)$/m.exec(text)?.[1] ?? cpu;
    flags = /^(?:flags|Features)\s*: (.+)$/m.exec(text)?.[1] ?? '';
  }
  const release = fs.existsSync('/etc/os-release')
    ? /^PRETTY_NAME="?([^"\n]+)/m.exec(fs.readFileSync('/etc/os-release', 'utf8'))?.[1]
    : undefined;
  return { os: release ?? process.platform, cpu, flags };
}

function runUrl(env = process.env) {
  if (!env.GITHUB_RUN_ID) return null;
  return `${env.GITHUB_SERVER_URL}/${env.GITHUB_REPOSITORY}/actions/runs/${env.GITHUB_RUN_ID}`;
}

function writeResults(options, measurement) {
  fs.writeFileSync(options.out, `${JSON.stringify(measurement, null, 2)}\n`);
  const summary = lib.summaryTable(measurement);
  console.log(`\n${summary}`);
  if (process.env.GITHUB_STEP_SUMMARY) {
    fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, summary);
  }
  const [, reference] = Object.keys(measurement.versions);
  const alerts = lib.findAlerts(measurement, reference);
  if (alerts.length && options.alerts) {
    fs.writeFileSync(options.alerts, lib.alertText(measurement, reference, alerts));
  }
}

async function main() {
  const { values: options } = parseArgs({
    options: {
      release: { type: 'string' },
      subject: { type: 'string' },
      against: { type: 'string', multiple: true },
      out: { type: 'string' },
      alerts: { type: 'string' },
    },
  });
  if (!options.out || Boolean(options.release) === Boolean(options.subject)) {
    throw new Error('Use --out, and either --release or --subject');
  }
  const chosen = chooseVersions(options);
  const work = fs.mkdtempSync(join(tmpdir(), 'fenmark-bench-pair-'));
  try {
    log(`versions: ${chosen.versions.map(({ name }) => name).join(', ')}`);
    const started = Date.now();
    const seconds = () => `${Math.round((Date.now() - started) / 1000)} s`;
    const versions = await Promise.all(
      chosen.versions.map((version) => build(prepare(version, work))),
    );
    log(`built in ${seconds()}`);
    const measurement = {
      schema: lib.SCHEMA,
      suite: lib.SUITE,
      subject: versions[0].name,
      ...(options.release ? { previous: chosen.previous } : {}),
      measuredAt: new Date().toISOString(),
      runUrl: runUrl(),
      runner: describeRunner(),
      versions: Object.fromEntries(versions.map(({ name, info }) => [name, info])),
      metrics: measureAll(versions, work),
    };
    log(`finished in ${seconds()}`);
    writeResults(options, measurement);
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

try {
  await main();
} catch (error) {
  console.error(`[bench] ${error.message}`);
  process.exitCode = 1;
}
