import test from 'node:test';
import assert from 'node:assert/strict';
import * as lib from './benchmark-lib.mjs';

const NAME = 'search/all_match';
const time = (median) => ({ median, low: median * 0.99, high: median * 1.01 });
const criterion = (fullId, point, extra = {}) => [
  JSON.stringify({ full_id: fullId, throughput: null, ...extra }),
  JSON.stringify({
    median: { point_estimate: point, confidence_interval: { lower_bound: 9, upper_bound: 11 } },
  }),
];
/** A finished measurement of `subject` against `release` with the given pass ratios. */
function measurement(ratios, { subject = 'master', release = 'v0.11.0', name = NAME } = {}) {
  const passes = ratios.map((ratio) => ({ [subject]: time(100 * ratio), [release]: time(100) }));
  const info = { commit: 'a'.repeat(40), date: '2026-12-27T00:00:00Z', rust: 'rustc 1.95.0' };
  return {
    schema: 1,
    suite: 1,
    subject,
    measuredAt: '2026-12-27T00:00:00Z',
    runUrl: null,
    runner: { os: 'Linux', cpu: 'CPU', flags: '' },
    versions: { [subject]: info, [release]: info },
    metrics: { [name]: lib.compareMetric(name, [subject, release], passes) },
  };
}

test('order of the passes: each version changes its position', () => {
  assert.deepEqual(lib.passOrders(['a', 'b']), [
    ['a', 'b'],
    ['b', 'a'],
    ['a', 'b'],
  ]);
  assert.deepEqual(lib.passOrders(['a', 'b', 'c']), [
    ['a', 'b', 'c'],
    ['b', 'c', 'a'],
    ['c', 'a', 'b'],
  ]);
});

test('median of ratios: one bad pass does not change the result', () => {
  const metric = measurement([1.02, 3, 1.01]).metrics[NAME];
  assert.equal(metric.ratios['v0.11.0'].median, 1.02);
  assert.deepEqual(metric.ratios['v0.11.0'].passes, [1.02, 3, 1.01]);
  assert.equal(metric.values.master.median, 102);
  assert.equal(lib.median([4, 1, 2, 3]), 2.5);
});

test('noise mark: it depends on the spread of the passes, not on the ratio', () => {
  assert.equal(lib.isNoisy([1.94, 2.0, 2.06]), false);
  assert.equal(lib.isNoisy([0.94, 1.0, 1.06]), true);
  assert.equal(measurement([1, 1, 1.2]).metrics[NAME].noisy, true);
});

test('missing result, wrong name and damaged Criterion file are errors', () => {
  assert.deepEqual(lib.readResult(NAME, ...criterion(NAME, 10)), { median: 10, low: 9, high: 11 });
  assert.equal(
    lib.readResult('backup/text', ...criterion('backup/text', 10, { throughput: { Bytes: 5 } }))
      .bytes,
    5,
  );
  assert.throws(() => lib.readResult(NAME, ...criterion('search/no_match', 10)), /found search/);
  for (const value of [0, -1, null]) {
    assert.throws(() => lib.readResult(NAME, ...criterion(NAME, value)), /not valid/);
  }
  assert.throws(() => lib.readResult(NAME, criterion(NAME, 1)[0], '{}'), /not valid/);
  assert.throws(() => lib.readResult(NAME, criterion(NAME, 1)[0], '{"med'), SyntaxError);
});

test('list of names: missing and unknown benchmarks are errors', () => {
  const names = lib.METRICS.map(({ name }) => name);
  assert.equal(new Set(names).size, 14);
  const output = names.map((name) => `${name}: benchmark\r\n`).join('\n');
  assert.deepEqual(lib.parseList(output), names);
  lib.checkList('v0.11.0', names);
  assert.throws(() => lib.checkList('v0.11.0', names.slice(1)), /Missing: journal/);
  assert.throws(() => lib.checkList('v0.11.0', [...names, 'new/one']), /Unknown: new\/one/);
  assert.throws(() => lib.checkList('v0.11.0', [...names, names[0]]), /do not agree/);
});

test('metric that is not supported: old releases have no JSON export', () => {
  assert.equal(lib.metricNames('v0.10.1').includes('export/json'), false);
  assert.equal(lib.metricNames('v0.7.0').length, 13);
  assert.equal(lib.metricNames('v0.12.0').length, 14);
  assert.deepEqual(lib.adapterFor('v0.9.0').features, ['api-v0-7']);
  assert.deepEqual(lib.adapterFor('v0.10.1').features, ['api-v0-10']);
  assert.deepEqual(lib.adapterFor('v0.11.0').features, []);
  assert.throws(() => lib.adapterFor('v0.6.9'), /older than/);
  const alone = lib.compareMetric(
    'export/json',
    ['v0.11.0'],
    [1, 2, 3].map(() => ({ 'v0.11.0': time(5) })),
  );
  assert.deepEqual([alone.ratios, alone.noisy], [{}, false]);
});

test('versions of a snapshot', () => {
  const tags = [
    'v0.10.0',
    'v0.6.9',
    'v0.7.0',
    'v0.7.1',
    'v0.9.0',
    'v0.10.1',
    'v0.11.0',
    'v0.12.0',
    'x',
    '',
  ];
  const versions = (tag) => lib.releaseVersions(tag, tags);
  assert.deepEqual(versions('v0.7.0'), { previous: null, versions: ['v0.7.0', 'v0.11.0'] });
  assert.deepEqual(versions('v0.7.1'), {
    previous: 'v0.7.0',
    versions: ['v0.7.1', 'v0.7.0', 'v0.11.0'],
  });
  assert.deepEqual(versions('v0.11.0'), { previous: 'v0.10.1', versions: ['v0.11.0', 'v0.10.1'] });
  assert.deepEqual(versions('v0.12.0'), { previous: 'v0.11.0', versions: ['v0.12.0', 'v0.11.0'] });
  assert.deepEqual(versions('v0.12.1').versions, ['v0.12.1', 'v0.12.0', 'v0.11.0']);
  assert.throws(() => versions('0.7.0'), /Not a version tag/);
});

test('alert rule', () => {
  const alerts = (ratios, group = 'alert') => {
    const result = measurement(ratios);
    result.metrics[NAME].group = group;
    return lib.findAlerts(result, 'v0.11.0');
  };
  assert.deepEqual(alerts([1.3, 1.3, 1.31]), [{ name: NAME, ratio: 1.3 }], 'above the limit');
  assert.deepEqual(alerts([1.24, 1.24, 1.24]), [], 'below the limit');
  assert.deepEqual(alerts([1.3, 1.6, 1.9]), [], 'noisy metric');
  assert.deepEqual(alerts([1.3, 1.3, 1.3], 'information'), [], 'information only metric');
  const result = measurement([1.3, 1.3, 1.3]);
  assert.match(
    lib.alertText(result, 'v0.11.0', lib.findAlerts(result, 'v0.11.0')),
    /all_match \| 1\.30×/,
  );
});

test('lock file: only the benchmark crate may change', () => {
  const block = (name, version = '1') =>
    `[[package]]\nname = "${name}"\nversion = "${version}"\n\n`;
  const old = `version = 4\n\n${block('a')}${block('b')}`;
  lib.checkLockFile(old, `version = 4\n\n${block('a')}${block('b')}${block('fenmark-bench')}`);
  lib.checkLockFile(old.replace(/\n/g, '\r\n'), old);
  lib.checkLockFile(`${old}${block('fenmark-bench')}`, `${old}${block('fenmark-bench', '2')}`);
  assert.throws(() => lib.checkLockFile(old, `${block('a')}${block('b', '2')}`), /name = "b"/);
});

test('releaseLtoMode derives per-version LTO from [profile.release]', () => {
  const fatAnchor = '[profile.release]\nopt-level = 3\nlto = true\n\n[profile.bench]\nlto = "thin"\n';
  const thinCurrent = '[profile.release]\nopt-level = 3\nlto = "thin"\n';
  assert.equal(lib.releaseLtoMode(fatAnchor), 'true');
  assert.equal(lib.releaseLtoMode(thinCurrent), 'thin');
  assert.equal(lib.releaseLtoMode('[workspace]\n', '[profile.release]\nlto = "fat"\n'), 'fat');
  assert.equal(lib.releaseLtoMode('[workspace]\n', ''), 'true');
});

test('release snapshot and frontend sizes', () => {
  const result = { ...measurement([1, 1, 1], { subject: 'v0.12.0' }), previous: 'v0.11.0' };
  const snapshot = lib.releaseSnapshot(result, { js: 1, css: 2 });
  assert.equal(snapshot.version, 'v0.12.0');
  assert.equal(snapshot.anchor, 'v0.11.0');
  assert.equal('subject' in snapshot, false);
  assert.throws(() => lib.releaseSnapshot(measurement([1, 1, 1])), /Not a version tag/);
  assert.deepEqual(
    [lib.parseBytes('12'), lib.parseBytes(''), lib.parseBytes(undefined)],
    [12, null, null],
  );
  assert.throws(() => lib.parseBytes('12; rm'), /Not a number/);
});

test('master.json keeps only the newest runs', () => {
  let file = null;
  const result = measurement([1.3, 1.3, 1.3]);
  for (let i = 0; i < lib.MASTER_RUNS_KEPT + 2; i++) {
    file = lib.addMasterRun(file, { ...result, measuredAt: String(i) }, 'v0.11.0');
  }
  assert.equal(file.runs.length, lib.MASTER_RUNS_KEPT);
  assert.equal(file.runs.at(-1).measuredAt, String(lib.MASTER_RUNS_KEPT + 1));
  assert.deepEqual(file.runs[0].metrics[NAME], {
    median: 130,
    ratio: 1.3,
    noisy: false,
    alert: true,
  });
});

test('sizes: published releases only, always in the same order', () => {
  const release = (tag, assets, draft = false) => ({ tag_name: tag, draft, assets });
  const a = release('v0.10.0', [
    { name: 'b', size: 2 },
    { name: 'a', size: 1 },
  ]);
  const b = release('v0.9.0', []);
  const file = lib.sizesFile([a, b, release('v1.0.0', [], true), release('nightly', [])]);
  assert.deepEqual(file, { schema: 1, releases: { 'v0.9.0': {}, 'v0.10.0': { a: 1, b: 2 } } });
  assert.equal(JSON.stringify(lib.sizesFile([b, a])), JSON.stringify(file));
});

test('text output', () => {
  assert.deepEqual([950, 1500, 2.5e6, 3e9].map(lib.formatTime), [
    '950 ns',
    '1.50 µs',
    '2.50 ms',
    '3.00 s',
  ]);
  assert.match(
    lib.summaryTable(measurement([1, 1, 1.2])),
    /search\/all_match \| 100 ns \| 1\.000 \| 1\.200 \| noisy/,
  );
});
