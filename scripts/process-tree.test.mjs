import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { descendantPids, terminateTree } from './process-tree.mjs';

test('descendantPids returns the whole tree and nothing else', () => {
  const ps = '  1     0\n 10     1\n 11    10\n 12    11\n 13    10\n 20     1\n';
  assert.deepEqual(descendantPids(ps, 10), [11, 13, 12]);
  assert.deepEqual(descendantPids(ps, 20), []);
});

test('descendantPids ignores malformed lines and parent cycles', () => {
  assert.deepEqual(descendantPids('PID PPID\n5 6\n6 5\n\n', 5), [6]);
});

test(
  'terminateTree stops a grandchild that the child does not stop',
  { skip: process.platform === 'win32' },
  async (t) => {
    const grandchild = 'setInterval(() => {}, 1000); console.log(process.pid)';
    const childScript =
      `require('node:child_process').spawn(process.execPath, ['-e', ${JSON.stringify(grandchild)}],` +
      " { stdio: 'inherit' }); setInterval(() => {}, 1000)";
    const child = spawn(process.execPath, ['-e', childScript], {
      stdio: ['ignore', 'pipe', 'inherit'],
    });
    const [data] = await once(child.stdout, 'data');
    const pid = Number(String(data).trim());
    t.after(() => {
      for (const leftover of [pid, child.pid]) {
        try {
          process.kill(leftover, 'SIGKILL');
        } catch {
          // already stopped
        }
      }
    });
    // stdout closes only when both processes that hold it have ended.
    // The exit event is separate: until Node reaps the child, its PID still exists.
    const ended = Promise.all([once(child.stdout, 'close'), once(child, 'exit')]);
    terminateTree(child.pid);
    const [, [, signal]] = await ended;
    assert.equal(signal, 'SIGTERM');
  },
);
