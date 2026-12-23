import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import {
  evaluateLocalCrapDelta,
  isNonLinuxRustFile,
  isNonLinuxRustFunction,
  parseChangedRustLines,
  runCrapAdvisory,
} from './crap-advisory.mjs';

const DELTA_SCHEMA = 'https://raw.githubusercontent.com/minikin/cargo-crap/main/schemas/delta-v2.json';

function fixture(t) {
  const base = process.platform === 'win32' ? join(tmpdir(), 'opencode') : tmpdir();
  mkdirSync(base, { recursive: true });
  const root = mkdtempSync(join(base, 'crap-advisory-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  mkdirSync(join(root, 'ci'));
  writeFileSync(
    join(root, 'ci/crap-baseline.json'),
    JSON.stringify({
      $schema: 'https://raw.githubusercontent.com/minikin/cargo-crap/main/schemas/report-v1.json',
      version: '0.6.1',
      entries: [{ file: 'src/a.rs', function: 'same_name', line: 1, cyclomatic: 2, crap: 600 }],
    }),
  );
  const calls = [];
  const run = (command) => {
    calls.push(command);
    return { success: true, output: 'cargo-crap 0.6.1\n' };
  };
  return { root, calls, run, freshCoverage: true };
}

test('local CRAP gate refuses an existing lcov without successful same-run coverage', (t) => {
  const options = fixture(t);
  mkdirSync(join(options.root, 'src-tauri'));
  writeFileSync(join(options.root, 'src-tauri/lcov.info'), 'old coverage');
  const result = runCrapAdvisory({ ...options, freshCoverage: false });
  assert.equal(result.kind, 'skipped');
  assert.match(result.message, /stale input/);
  assert.deepEqual(options.calls, []);
});

test('local CRAP gate reports missing and wrong-version tools without installing anything', (t) => {
  const options = fixture(t);
  const missing = runCrapAdvisory({ ...options, run: () => ({ success: false }) });
  assert.equal(
    missing.message,
    'CRAP check skipped (install cargo-crap 0.6.1 for the local CRAP gate)',
  );
  const wrong = runCrapAdvisory({
    ...options,
    run: () => ({ success: true, output: 'cargo-crap 0.7.0\n' }),
  });
  assert.equal(wrong.kind, 'skipped');
  assert.match(wrong.message, /version mismatch/);
  assert.ok(!existsSync(join(options.root, 'crap-baseline-input.json')));
});

test('local CRAP gate prepares a temporary path-aligned copy without changing the canonical baseline', (t) => {
  const options = fixture(t);
  const before = readFileSync(join(options.root, 'ci/crap-baseline.json'), 'utf8');
  writeFileSync(join(options.root, 'crap-delta.json'), 'stale delta');
  const result = runCrapAdvisory({
    ...options,
    run: (command) => {
      if (command.startsWith('cargo crap --workspace')) {
        assert.ok(!existsSync(join(options.root, 'crap-delta.json')));
        assert.ok(
          command.includes('--exclude "**/tests.rs" --exclude "**/test_support.rs"'),
          'portable shell quotes',
        );
      }
      return options.run(command);
    },
  });
  assert.equal(result.kind, 'pass');
  assert.equal(options.calls.length, 3);
  assert.equal(readFileSync(join(options.root, 'ci/crap-baseline.json'), 'utf8'), before);
  const input = JSON.parse(readFileSync(join(options.root, 'crap-baseline-input.json'), 'utf8'));
  assert.equal(input.entries[0].file, options.root.replaceAll('\\', '/') + '/src/a.rs');
  assert.equal(input.entries[0].crap, 600);
});

test('local CRAP gate distinguishes policy fail (exit 1) from tool/input errors (exit 2)', (t) => {
  const options = fixture(t);
  const toolErr = runCrapAdvisory({
    ...options,
    run: (command) =>
      command.startsWith('node ') ? { success: false, error: { status: 2 } } : options.run(command),
  });
  assert.equal(toolErr.kind, 'tool-error');
  assert.match(toolErr.message, /input\/tool failure/);

  const analyzerFailed = runCrapAdvisory({
    ...options,
    run: (command) =>
      command.startsWith('cargo crap --workspace')
        ? { success: false, error: { status: 101 } }
        : options.run(command),
  });
  assert.equal(analyzerFailed.kind, 'tool-error');
  assert.match(analyzerFailed.message, /analyzer failed/);

  const policyFail = runCrapAdvisory({
    ...options,
    platform: 'linux',
    run: (command) => {
      if (command.startsWith('cargo crap --workspace')) {
        writeFileSync(
          join(options.root, 'crap-delta.json'),
          JSON.stringify({
            $schema: DELTA_SCHEMA,
            version: '0.6.1',
            diagnostics: { matched_files: 1 },
            removed: [],
            entries: [
              {
                file: join(options.root, 'src/a.rs'),
                function: 'regressed_fn',
                line: 10,
                cyclomatic: 2,
                coverage: 50,
                crap: 2.5,
                baseline_crap: 2.0,
                delta: 0.5,
                status: 'regressed',
              },
            ],
          }),
        );
      }
      if (command.startsWith('node ')) return { success: false, error: { status: 1 } };
      return options.run(command);
    },
  });
  assert.equal(policyFail.kind, 'fail');
  assert.equal(policyFail.offenders.length, 1);
  assert.match(policyFail.details[0], /regressed_fn/);
});

test('local CRAP gate exposes input failure and refuses to overwrite an invalid baseline', (t) => {
  const options = fixture(t);
  writeFileSync(join(options.root, 'ci/crap-baseline.json'), '{bad');
  const result = runCrapAdvisory(options);
  assert.equal(result.kind, 'tool-error');
  assert.equal(readFileSync(join(options.root, 'ci/crap-baseline.json'), 'utf8'), '{bad');
});

test('parseChangedRustLines extracts added lines and pure-deletion anchors for .rs files only', () => {
  const diff = [
    'diff --git a/src/App.tsx b/src/App.tsx',
    '+++ b/src/App.tsx',
    '@@ -1,1 +1,2 @@',
    '+const x = 1;',
    'diff --git a/src-tauri/src/commands/backup_triggers.rs b/src-tauri/src/commands/backup_triggers.rs',
    '+++ b/src-tauri/src/commands/backup_triggers.rs',
    '@@ -82,1 +82,2 @@',
    '+let _ = spawn();',
    '+    .map_err(log_err);',
    '@@ -120,3 +121,0 @@',
    '-old_line();',
  ].join('\n');

  const changed = parseChangedRustLines(diff);
  assert.equal(changed.has('src/App.tsx'), false);
  assert.deepEqual([...changed.get('src-tauri/src/commands/backup_triggers.rs')], [82, 83, 121.5]);
});

test('detects non-Linux cfg modules and functions', (t) => {
  const { root } = fixture(t);
  mkdirSync(join(root, 'crates/core/src/config'), { recursive: true });
  writeFileSync(
    join(root, 'crates/core/src/config.rs'),
    '#[cfg(windows)]\nmod win_atomic;\nmod shared;\n',
  );
  writeFileSync(
    join(root, 'crates/core/src/config/win_atomic.rs'),
    'pub fn replace_file_with() {}\n',
  );
  writeFileSync(join(root, 'crates/core/src/config/shared.rs'), 'pub fn cross_platform() {}\n');
  writeFileSync(
    join(root, 'crates/core/src/screen_lock.rs'),
    '#[cfg(target_os = "windows")]\n/// doc\npub fn init() {}\n\npub fn other() {}\n',
  );

  assert.equal(isNonLinuxRustFile(root, 'crates/core/src/config/win_atomic.rs'), true);
  assert.equal(isNonLinuxRustFile(root, 'crates/core/src/config/shared.rs'), false);
  assert.equal(isNonLinuxRustFunction(root, 'crates/core/src/screen_lock.rs', 3), true);
  assert.equal(isNonLinuxRustFunction(root, 'crates/core/src/screen_lock.rs', 5), false);
});

test('Windows local evaluation blocks #[cfg(windows)] new functions with CC > 4 even when locally covered', (t) => {
  const { root } = fixture(t);
  mkdirSync(join(root, 'crates/core/src/config'), { recursive: true });
  writeFileSync(join(root, 'crates/core/src/config.rs'), '#[cfg(windows)]\nmod win_atomic;\n');
  writeFileSync(join(root, 'crates/core/src/config/win_atomic.rs'), 'pub fn a() {}\n');

  const delta = {
    $schema: DELTA_SCHEMA,
    version: '0.6.1',
    diagnostics: { matched_files: 2 },
    removed: [],
    entries: [
      {
        file: join(root, 'crates/core/src/config/win_atomic.rs'),
        function: 'current_user_sid_string',
        line: 59,
        cyclomatic: 6,
        coverage: 95,
        crap: 6.0045,
        baseline_crap: null,
        delta: null,
        status: 'new',
      },
      {
        file: join(root, 'crates/core/src/config/win_atomic.rs'),
        function: 'small_helper',
        line: 100,
        cyclomatic: 4,
        coverage: 90,
        crap: 4.016,
        baseline_crap: null,
        delta: null,
        status: 'new',
      },
    ],
  };

  const result = evaluateLocalCrapDelta({
    delta,
    baseline: { entries: [] },
    root,
    platform: 'win32',
    changedRustFiles: new Map([['crates/core/src/config/win_atomic.rs', null]]),
  });

  assert.equal(result.blocking.length, 1);
  assert.equal(result.blocking[0].function, 'current_user_sid_string');
  assert.match(result.blocking[0].reason, /Linux 0%-coverage CRAP 42 > 30/);
});

test('Windows local evaluation ignores untouched functions that the Linux baseline does not list', (t) => {
  const { root } = fixture(t);
  const file = 'crates/core/src/screen_lock.rs';
  mkdirSync(join(root, 'crates/core/src'), { recursive: true });
  writeFileSync(join(root, file), '#[cfg(windows)]\npub fn init() {}\n');
  const entry = (name, line, cyclomatic, crap) => ({
    file: join(root, file),
    function: name,
    line,
    cyclomatic,
    coverage: 0,
    crap,
    baseline_crap: null,
    delta: null,
    status: 'new',
  });
  const evaluate = (changedLines) =>
    evaluateLocalCrapDelta({
      delta: {
        $schema: DELTA_SCHEMA,
        version: '0.6.1',
        diagnostics: { matched_files: 1 },
        removed: [],
        entries: [entry('init', 28, 7, 56), entry('small', 170, 1, 2)],
      },
      baseline: { entries: [] },
      root,
      platform: 'win32',
      changedRustFiles: new Map([[file, changedLines]]),
    });

  const untouched = evaluate(new Set([179, 199]));
  assert.deepEqual(untouched.blocking, []);
  assert.deepEqual(
    untouched.crossOsNoise.map((item) => item.function),
    ['init'],
  );

  // A function that the diff adds or edits still blocks, and so does a whole new file.
  assert.deepEqual(
    evaluate(new Set([28, 29])).blocking.map((item) => item.function),
    ['init'],
  );
  assert.deepEqual(
    evaluate(null).blocking.map((item) => item.function),
    ['init'],
  );
});

test('Windows local evaluation blocks modified regressed functions but ignores untouched cross-OS noise', (t) => {
  const { root } = fixture(t);
  const delta = {
    $schema: DELTA_SCHEMA,
    version: '0.6.1',
    diagnostics: { matched_files: 2 },
    removed: [],
    entries: [
      {
        file: join(root, 'src-tauri/src/commands/backup_triggers.rs'),
        function: 'snapshot_detached',
        line: 76,
        cyclomatic: 2,
        coverage: 75,
        crap: 2.0018,
        baseline_crap: 1.0004,
        delta: 1.0014,
        status: 'regressed',
      },
      {
        file: join(root, 'src-tauri/src/commands/backup_triggers.rs'),
        function: 'untouched_sibling',
        line: 200,
        cyclomatic: 3,
        coverage: 80,
        crap: 3.072,
        baseline_crap: 3.0,
        delta: 0.072,
        status: 'regressed',
      },
      {
        file: join(root, 'crates/core/src/untouched.rs'),
        function: 'windows_brace_noise',
        line: 10,
        cyclomatic: 2,
        coverage: 71.4,
        crap: 2.093,
        baseline_crap: 2.0,
        delta: 0.093,
        status: 'regressed',
      },
    ],
  };

  const result = evaluateLocalCrapDelta({
    delta,
    baseline: { entries: [] },
    root,
    platform: 'win32',
    changedRustFiles: new Map([
      ['src-tauri/src/commands/backup_triggers.rs', new Set([85, 105])],
    ]),
  });

  assert.equal(result.blocking.length, 1);
  assert.equal(result.blocking[0].function, 'snapshot_detached');
  assert.equal(result.crossOsNoise.length, 2);
});

// Evaluates one regressed function against a diff of its file.
function evaluateRegressed(t, { source, line, hunks }) {
  const { root } = fixture(t);
  mkdirSync(join(root, 'src'));
  writeFileSync(join(root, 'src/a.rs'), source.join('\n'));
  return evaluateLocalCrapDelta({
    delta: {
      entries: [
        {
          file: join(root, 'src/a.rs'),
          function: 'first',
          line,
          cyclomatic: 3,
          crap: 4.125,
          baseline_crap: 3.79,
          delta: 0.335,
          status: 'regressed',
        },
      ],
    },
    baseline: { entries: [] },
    root,
    platform: 'win32',
    changedRustFiles: parseChangedRustLines(['+++ b/src/a.rs', ...hunks].join('\n')),
  });
}

test('a changed doc comment of the next function does not touch a function', (t) => {
  const result = evaluateRegressed(t, {
    source: ['fn first() {', '    work();', '}', '', '/// New text', 'fn second() {}'],
    line: 1,
    hunks: ['@@ -4,0 +5 @@', '+/// New text'],
  });
  assert.equal(result.blocking.length, 0);
  assert.equal(result.crossOsNoise.length, 1);
});

test('code deleted after the last function does not touch it', (t) => {
  for (const hunk of ['@@ -4,5 +3,0 @@', '@@ -5,5 +4,0 @@']) {
    const result = evaluateRegressed(t, {
      source: ['fn first() {', '    work();', '}', '', '#[cfg(test)]', 'mod tests {}'],
      line: 1,
      hunks: [hunk, '-fn deleted() {}'],
    });
    assert.equal(result.blocking.length, 0, hunk);
  }
});

test('a changed or deleted line inside a function, or its own attribute, still fails', (t) => {
  const source = ['/// Doc', '#[inline]', 'fn first() {', '    work();', '}'];
  for (const hunk of [
    ['@@ -4 +4 @@', '-    old();', '+    work();'],
    ['@@ -5,2 +4,0 @@', '-    old();'],
    ['@@ -1,0 +2 @@', '+#[inline]'],
  ]) {
    const result = evaluateRegressed(t, { source, line: 3, hunks: hunk });
    assert.equal(result.blocking.length, 1, hunk[0]);
  }
});

test('real optional-tool caller continues with PATH empty', () => {
  const result = spawnSync(
    process.execPath,
    [
      '--input-type=module',
      '-e',
      `
    import {execSync} from 'node:child_process';
    import {runCrapAdvisory} from './scripts/crap-advisory.mjs';
    const result=runCrapAdvisory({root:process.cwd(),freshCoverage:true,run:command=>{
      try {return {success:true,output:execSync(command,{encoding:'utf8',stdio:'pipe'})};}
      catch(error) {return {success:false,error};}
    }});
    console.log(result.message);
    if(result.kind!=='skipped') process.exitCode=1;
  `,
    ],
    { encoding: 'utf8', env: { ...process.env, PATH: '' } },
  );
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /CRAP check skipped \(install cargo-crap 0\.6\.1/);
});

test('pre-commit records fresh coverage and fails on blocking CRAP violations', () => {
  const source = readFileSync(new URL('pre-commit.js', import.meta.url), 'utf8');
  assert.match(
    source,
    /freshBackendCoverage = lcov\.size > 0 && lcov\.mtimeMs > coverageStartedAt/,
  );
  assert.ok(
    source.indexOf('removeCoverageObjects(') < source.indexOf('cargo llvm-cov nextest'),
    'stale binaries are removed before the coverage run',
  );
  const caller = source.slice(source.indexOf('// 7b.'), source.indexOf('// 8.'));
  assert.match(caller, /freshCoverage: freshBackendCoverage/);
  assert.match(caller, /results\.failed\.push\('CRAP Policy Gate'\)/);
  assert.match(caller, /results\.warnings\.push/);
});
