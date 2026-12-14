import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, symlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { checkSync, findToolchainSteps, parseChannel } from './check-rust-toolchain-sync.mjs';

const TOML = '[toolchain]\nchannel = "1.95"\ncomponents = ["clippy"]\n';
const step = (input) => `jobs:
  build:
    steps:
      - uses: dtolnay/rust-toolchain@abc # stable
        with:
${input}
      - name: Next step
        run: echo toolchain
`;

test('parseChannel reads the pinned channel and rejects a file without one', () => {
  assert.equal(parseChannel(TOML), '1.95');
  assert.throws(() => parseChannel('[toolchain]\n'), /no channel/);
});

test('checkSync accepts a matching pin, quoted or not', () => {
  for (const value of ['"1.95"', "'1.95'", '1.95 # pinned']) {
    const result = checkSync(TOML, { 'ci.yml': step(`          toolchain: ${value}`) });
    assert.deepEqual(result, { channel: '1.95', checked: 1, violations: [] });
  }
});

test('checkSync reports the file and line of a different toolchain', () => {
  const { violations } = checkSync(TOML, { 'ci.yml': step('          toolchain: stable') });
  assert.deepEqual(violations, ['ci.yml:4: toolchain is stable, expected "1.95"']);
});

test('checkSync reports a step without a toolchain input', () => {
  const { violations } = checkSync(TOML, { 'ci.yml': step('          components: clippy') });
  assert.deepEqual(violations, ['ci.yml:4: toolchain is not set, expected "1.95"']);
});

test('a step never takes the toolchain of the step after it', () => {
  const workflow = `    steps:
      - name: Install Rust
        uses: dtolnay/rust-toolchain@abc

      - uses: dtolnay/rust-toolchain@abc
        with:
          toolchain: "1.95"
`;
  assert.deepEqual(findToolchainSteps(workflow), [
    { line: 3, toolchain: null },
    { line: 5, toolchain: '1.95' },
  ]);
});

test('CRLF workflows are read the same way', () => {
  const workflow = step('          toolchain: "1.95"').replaceAll('\n', '\r\n');
  assert.deepEqual(checkSync(TOML, { 'ci.yml': workflow }).violations, []);
});

test('the check runs when the script path goes through a directory link', () => {
  const dir = mkdtempSync(join(tmpdir(), 'toolchain-sync-'));
  const link = join(dir, 'scripts');
  try {
    // Only Windows reads the type argument; a junction needs no elevated rights there.
    symlinkSync(dirname(fileURLToPath(import.meta.url)), link, 'junction');
    const script = join(link, 'check-rust-toolchain-sync.mjs');
    const run = spawnSync(process.execPath, [script], { encoding: 'utf8' });
    assert.equal(run.status, 0, run.stderr);
    assert.match(run.stdout, /pins match rust-toolchain\.toml/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
