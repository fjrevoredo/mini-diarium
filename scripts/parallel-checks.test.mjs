import test from 'node:test';
import assert from 'node:assert/strict';

import { packageScript, runChecks, runCommand } from './parallel-checks.mjs';

const node = (code) => [process.execPath, '-e', code];

test('packageScript uses the running package manager', () => {
  assert.deepEqual(packageScript('lint', { npm_execpath: 'C:\\tools\\bun.exe' }), [
    'C:\\tools\\bun.exe',
    'run',
    'lint',
  ]);
  assert.deepEqual(packageScript('lint', { npm_execpath: '/usr/lib/npm-cli.js' }), [
    process.execPath,
    '/usr/lib/npm-cli.js',
    'run',
    'lint',
  ]);
  assert.deepEqual(packageScript('lint', {}), ['bun', 'run', 'lint']);
});

test('runCommand captures stdout and stderr and reports the exit code', async () => {
  const passed = await runCommand(node("console.log('out'); console.error('err')"));
  assert.equal(passed.success, true);
  assert.match(passed.output, /out/);
  assert.match(passed.output, /err/);

  const failed = await runCommand(node("console.log('reason'); process.exitCode = 3"));
  assert.equal(failed.success, false);
  assert.match(failed.output, /reason/);
});

test('a command that cannot start is a failure, not an exception', async () => {
  const result = await runCommand(['fenmark-no-such-command']);
  assert.equal(result.success, false);
  assert.match(result.output, /Could not start fenmark-no-such-command/);
});

test('runChecks starts all checks at once and reports them in list order', async () => {
  const started = [];
  const finish = {};
  const run = ([name]) => {
    started.push(name);
    return new Promise((resolve) => {
      finish[name] = () => resolve({ success: true, output: name });
    });
  };
  const reported = [];
  const done = runChecks(
    [
      { name: 'slow', commands: [['slow']] },
      { name: 'fast', commands: [['fast']] },
    ],
    (result) => reported.push(result.name),
    { run },
  );
  assert.deepEqual(started, ['slow', 'fast']);
  finish.fast();
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(reported, []);
  finish.slow();
  await done;
  assert.deepEqual(reported, ['slow', 'fast']);
});

test('one failed command fails its check, and the other checks still run', async () => {
  const outcomes = { bad: false, good: true };
  const run = async ([name]) => ({ success: outcomes[name], output: `${name};` });
  const results = await runChecks(
    [
      { name: 'mixed', commands: [['bad'], ['good']] },
      { name: 'clean', commands: [['good']] },
    ],
    () => {},
    { run },
  );
  assert.deepEqual(
    results.map(({ name, success, output }) => ({ name, success, output })),
    [
      { name: 'mixed', success: false, output: 'bad;good;' },
      { name: 'clean', success: true, output: 'good;' },
    ],
  );
});
