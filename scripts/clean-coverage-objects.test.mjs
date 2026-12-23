import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { test } from 'node:test';
import { coverageTargetDir, removeCoverageObjects } from './clean-coverage-objects.mjs';

test('removes workspace binaries, also of crate types that are no longer built', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'coverage-objects-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const debug = join(root, 'target/llvm-cov-target/debug');
  mkdirSync(join(debug, 'deps'), { recursive: true });
  const stale = [
    'mini-diarium.exe',
    'deps/mini_diarium_lib.dll',
    'deps/libmini_diarium_lib.so',
    'deps/mini_diarium_core-60ecf8b6bd5f9e93.exe',
    'deps/mini_diarium_core-60ecf8b6bd5f9e93',
  ];
  const kept = [
    'deps/serde_derive-4bec246c858b7ab4.dll',
    'deps/mini_diarium_lib-74e7a61dc455f708.d',
    'deps/libmini_diarium_lib-74e7a61dc455f708.rlib',
  ];
  for (const file of [...stale, ...kept]) writeFileSync(join(debug, file), '');

  const removed = removeCoverageObjects(root, {});
  assert.deepEqual(removed.sort(), stale.map((file) => join(debug, file)).sort());
  for (const file of kept) assert.ok(existsSync(join(debug, file)), file);
});

test('accepts a missing target directory', () => {
  assert.deepEqual(removeCoverageObjects(join(tmpdir(), 'no-such-coverage-root'), {}), []);
});

test('uses the same target directory as cargo-llvm-cov', () => {
  const root = resolve('repo');
  assert.equal(coverageTargetDir(root, {}), join(root, 'target', 'llvm-cov-target'));
  assert.equal(
    coverageTargetDir(root, { CARGO_TARGET_DIR: 'other' }),
    join(root, 'other', 'llvm-cov-target'),
  );
  assert.equal(coverageTargetDir(root, { CARGO_LLVM_COV_TARGET_DIR: 'cov' }), join(root, 'cov'));
});
