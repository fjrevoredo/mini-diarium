/**
 * Rules and calculations of the benchmarks, without side effects.
 * Used by benchmark-pair.mjs and benchmark-publish.mjs. Guide: benchmarks/AGENTS.md
 */

/** Version of the format of the files on gh-pages. */
export const SCHEMA = 1;
/** Raise it when the suite changes how it measures. Give a changed metric a new name. */
export const SUITE = 1;
/** The first release that the suite supports. */
export const FIRST_VERSION = 'v0.7.0';
/** Every snapshot also measures this release, so all snapshots have one common reference. */
export const ANCHOR = 'v0.11.0';
export const PASSES = 3;
/** Highest pass ratio / lowest pass ratio of a result that can be trusted. */
export const NOISE_LIMIT = 1.1;
/** A slowdown above this ratio gives an alert on master. It never fails the job. */
export const ALERT_LIMIT = 1.25;
export const MASTER_RUNS_KEPT = 3000;

/**
 * The only list of the benchmarks in crates/fenmark-bench.
 * group: 'alert' = a slowdown gives an alert; 'information' = too much noise for that.
 */
export const METRICS = [
  { name: 'journal/unlock_password', group: 'alert' },
  { name: 'journal/open_device_key', group: 'alert' },
  { name: 'entry/load_day', group: 'alert' },
  { name: 'entry/save_text', group: 'alert' },
  { name: 'entry/save_image', group: 'alert' },
  { name: 'calendar/dates', group: 'alert' },
  { name: 'timeline/list', group: 'alert' },
  { name: 'search/all_match', group: 'alert' },
  { name: 'search/no_match', group: 'alert' },
  { name: 'export/json', group: 'alert' },
  { name: 'backup/text', group: 'alert' },
  { name: 'backup/images', group: 'alert' },
  { name: 'crypto/encrypt_10k', group: 'alert' },
  { name: 'crypto/decrypt_10k', group: 'alert' },
];

/** Newest first. `from` is the first version that uses the adapter. */
const ADAPTERS = [
  { from: 'v0.11.0', features: [], unsupported: [] },
  { from: 'v0.10.0', features: ['api-v0-10'], unsupported: ['export/json'] },
  { from: FIRST_VERSION, features: ['api-v0-7'], unsupported: ['export/json'] },
];

export function parseVersion(tag) {
  const match = /^v(\d+)\.(\d+)\.(\d+)$/.exec(tag ?? '');
  if (!match) throw new Error(`Not a version tag: ${tag}`);
  return match.slice(1).map(Number);
}

export function compareVersions(a, b) {
  const [left, right] = [parseVersion(a), parseVersion(b)];
  const index = left.findIndex((part, i) => part !== right[i]);
  return index < 0 ? 0 : left[index] - right[index];
}

/** The Cargo features and the missing metrics for the source code of a version. */
export function adapterFor(version) {
  const adapter = ADAPTERS.find(({ from }) => compareVersions(version, from) >= 0);
  if (!adapter) throw new Error(`${version} is older than ${FIRST_VERSION}`);
  return adapter;
}

export function metricNames(version) {
  const { unsupported } = adapterFor(version);
  return METRICS.map(({ name }) => name).filter((name) => !unsupported.includes(name));
}

/** The highest measurable release below `tag`, or null. */
export function previousRelease(tag, tags) {
  const older = tags
    .filter((other) => /^v\d+\.\d+\.\d+$/.test(other))
    .filter((other) => compareVersions(other, FIRST_VERSION) >= 0)
    .filter((other) => compareVersions(other, tag) < 0);
  return older.sort(compareVersions).at(-1) ?? null;
}

/** The versions to measure for a snapshot: the tag first, and no version two times. */
export function releaseVersions(tag, tags) {
  adapterFor(tag);
  const previous = previousRelease(tag, tags);
  const versions = [tag, previous, ANCHOR].filter(Boolean);
  return { previous, versions: [...new Set(versions)] };
}

/** One order for each pass. Each version is first in a different pass, as far as possible. */
export function passOrders(versions, passes = PASSES) {
  return Array.from({ length: passes }, (_, pass) => {
    const start = pass % versions.length;
    return [...versions.slice(start), ...versions.slice(0, start)];
  });
}

export function median(values) {
  if (values.length === 0) throw new Error('No values');
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

/** How much the passes differ: 1 means that they are equal. */
export const spread = (ratios) => Math.max(...ratios) / Math.min(...ratios);

export const isNoisy = (ratios) => spread(ratios) > NOISE_LIMIT;

/** Reads the text output of `--list`. */
export function parseList(output) {
  return [...output.matchAll(/^(\S+): benchmark\r?$/gm)].map((match) => match[1]);
}

/** Fails when the program and METRICS do not have exactly the same benchmarks. */
export function checkList(version, listed) {
  const expected = metricNames(version);
  const missing = expected.filter((name) => !listed.includes(name));
  const unknown = listed.filter((name) => !expected.includes(name));
  if (missing.length || unknown.length || listed.length !== expected.length) {
    throw new Error(
      `${version}: the benchmarks do not agree with METRICS. ` +
        `Missing: ${missing.join(', ') || 'none'}. Unknown: ${unknown.join(', ') || 'none'}.`,
    );
  }
}

/** Checks the two result files of Criterion and returns the times in nanoseconds. */
export function readResult(name, benchmarkText, estimatesText) {
  const benchmark = JSON.parse(benchmarkText);
  if (benchmark.full_id !== name) {
    throw new Error(`Expected a result of ${name}, found ${benchmark.full_id}`);
  }
  const estimate = JSON.parse(estimatesText).median;
  const result = {
    median: estimate?.point_estimate,
    low: estimate?.confidence_interval?.lower_bound,
    high: estimate?.confidence_interval?.upper_bound,
  };
  for (const [key, value] of Object.entries(result)) {
    if (!Number.isFinite(value) || value <= 0) throw new Error(`${name}: ${key} is not valid`);
  }
  const bytes = benchmark.throughput?.Bytes;
  return bytes === undefined ? result : { ...result, bytes };
}

const round = (value, digits) => Number(value.toPrecision(digits));

/**
 * Compares the first version with each other one.
 * passes: one object for each pass, `{ [version]: { median, low, high, bytes? } }`.
 * A ratio above 1 means that the first version is slower.
 */
export function compareMetric(name, versions, passes) {
  const [subject, ...others] = versions;
  const ratios = {};
  for (const other of others) {
    const all = passes.map((pass) => pass[subject].median / pass[other].median);
    ratios[other] = { median: round(median(all), 5), passes: all.map((ratio) => round(ratio, 5)) };
  }
  const values = {};
  for (const version of versions) {
    const sorted = passes.map((pass) => pass[version]).sort((a, b) => a.median - b.median);
    const { median: middle, low, high } = sorted[Math.floor(sorted.length / 2)];
    values[version] = { median: round(middle, 6), low: round(low, 6), high: round(high, 6) };
  }
  const bytes = passes[0][subject].bytes;
  return {
    group: METRICS.find((metric) => metric.name === name).group,
    ...(bytes === undefined ? {} : { bytes }),
    values,
    ratios,
    noisy: Object.values(ratios).some((ratio) => isNoisy(ratio.passes)),
  };
}

export const maxSpread = (metric) =>
  Math.max(1, ...Object.values(metric.ratios).map((ratio) => spread(ratio.passes)));

/** Cargo.lock of an old version must stay the same, except for the new crate. */
export function checkLockFile(before, after) {
  const packages = (text) =>
    new Set(
      text
        .replaceAll('\r\n', '\n')
        .split('[[package]]\n')
        .slice(1)
        .map((block) => block.trim()),
    );
  const [old, now] = [packages(before), packages(after)];
  const removed = [...old].filter((block) => !now.has(block));
  const added = [...now].filter((block) => !old.has(block));
  const others = added.filter((block) => !block.startsWith('name = "fenmark-bench"\n'));
  const change = [...removed, ...others].map((block) => block.split('\n')[0]);
  // The current version already has the crate in its lock file.
  if (change.some((line) => line !== 'name = "fenmark-bench"')) {
    throw new Error(`Cargo.lock changed other packages: ${change.join(', ')}`);
  }
}

/** Metrics of a master run that are clearly slower than the release. */
export function findAlerts(measurement, release) {
  return Object.entries(measurement.metrics)
    .filter(([, metric]) => metric.group === 'alert' && !metric.noisy)
    .map(([name, metric]) => ({ name, ratio: metric.ratios[release]?.median }))
    .filter(({ ratio }) => ratio > ALERT_LIMIT);
}

export function formatTime(nanoseconds) {
  const [limit, unit] = [
    [1e9, 's'],
    [1e6, 'ms'],
    [1e3, 'µs'],
  ].find(([size]) => nanoseconds >= size) ?? [1, 'ns'];
  return `${(nanoseconds / limit).toPrecision(3)} ${unit}`;
}

/** A Markdown table for the job summary. */
export function summaryTable(measurement) {
  const { subject, metrics } = measurement;
  const others = Object.keys(measurement.versions).filter((version) => version !== subject);
  const columns = others.map((other) => `/ ${other}`).join(' | ');
  const lines = [
    `### ${subject} compared with ${others.join(' and ')}`,
    '',
    `CPU: ${measurement.runner.cpu}. A ratio above 1 means slower.`,
    '',
    `| Metric | ${subject} | ${columns} | Spread |  |`,
    `|---|---:|${others.map(() => '---:|').join('')}---:|---|`,
  ];
  for (const [name, metric] of Object.entries(metrics)) {
    const ratios = others.map((other) => metric.ratios[other]?.median.toFixed(3) ?? '–');
    const notes = [metric.noisy && 'noisy', metric.group === 'information' && 'information only'];
    lines.push(
      `| ${name} | ${formatTime(metric.values[subject].median)} | ${ratios.join(' | ')} | ` +
        `${maxSpread(metric).toFixed(3)} | ${notes.filter(Boolean).join(', ')} |`,
    );
  }
  return `${lines.join('\n')}\n`;
}

export function alertText(measurement, release, alerts) {
  const rows = alerts.map(({ name, ratio }) => `| ${name} | ${ratio.toFixed(2)}× |`);
  return [
    `**Benchmark alert:** slower than ${release} by more than ${Math.round((ALERT_LIMIT - 1) * 100)}%, ` +
      'measured on the same machine.',
    '',
    '| Metric | Time |',
    '|---|---:|',
    ...rows,
    '',
    ...(measurement.runUrl ? [`[Run](${measurement.runUrl})`, ''] : []),
  ].join('\n');
}

/** The permanent file of one release. */
export function releaseSnapshot(measurement, frontend = null) {
  const { subject, previous, ...rest } = measurement;
  parseVersion(subject);
  return { ...rest, version: subject, anchor: ANCHOR, previous: previous ?? null, frontend };
}

/**
 * Extracts `[profile.release].lto` from a version's Cargo manifests so each version
 * (including older anchors such as v0.11.0 whose `[profile.bench]` used thin LTO)
 * is benchmarked with the exact LTO mode that version shipped.
 */
export function releaseLtoMode(rootCargoToml, appCargoToml = '') {
  const ltoLineRe = /^lto\s*=\s*(true|false|"(?:thin|fat|off)")$/;
  for (const text of [rootCargoToml, appCargoToml]) {
    if (typeof text !== 'string' || !text) continue;
    let inReleaseProfile = false;
    for (const rawLine of text.split(/\r?\n/)) {
      const line = rawLine.split('#', 1)[0].trim();
      if (!line) continue;
      if (line.startsWith('[')) {
        inReleaseProfile = line === '[profile.release]';
        continue;
      }
      if (!inReleaseProfile) continue;
      const match = ltoLineRe.exec(line);
      if (match) {
        return match[1].replaceAll('"', '');
      }
    }
  }
  return 'true';
}

/** The new state of master.json with one more run. */
export function addMasterRun(file, measurement, release) {
  const alerts = new Set(findAlerts(measurement, release).map(({ name }) => name));
  const { commit, date } = measurement.versions[measurement.subject];
  const metrics = {};
  for (const [name, metric] of Object.entries(measurement.metrics)) {
    metrics[name] = {
      median: metric.values[measurement.subject].median,
      // A metric that the release does not support has no ratio.
      ratio: metric.ratios[release]?.median ?? null,
      noisy: metric.noisy,
      alert: alerts.has(name),
    };
  }
  const run = {
    commit,
    date,
    measuredAt: measurement.measuredAt,
    runUrl: measurement.runUrl,
    cpu: measurement.runner.cpu,
    release,
    metrics,
  };
  const runs = [...(file?.runs ?? []), run].slice(-MASTER_RUNS_KEPT);
  return { schema: SCHEMA, runs };
}

/** sizes.json from the release list of the GitHub API. The same input gives the same file. */
export function sizesFile(releases) {
  const published = releases
    .filter((release) => !release.draft && /^v\d+\.\d+\.\d+$/.test(release.tag_name))
    .sort((a, b) => compareVersions(a.tag_name, b.tag_name));
  const sizes = {};
  for (const { tag_name: tag, assets } of published) {
    const byName = [...assets].sort((a, b) => (a.name < b.name ? -1 : 1));
    sizes[tag] = Object.fromEntries(byName.map(({ name, size }) => [name, size]));
  }
  return { schema: SCHEMA, releases: sizes };
}

/** An optional byte count from a workflow input. */
export function parseBytes(text) {
  if (!text) return null;
  if (!/^\d+$/.test(text)) throw new Error(`Not a number of bytes: ${text}`);
  return Number(text);
}
