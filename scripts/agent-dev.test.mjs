import { test } from 'node:test';
import assert from 'node:assert/strict';
import { manifestMatches, missingTools } from './agent-dev/doctor.mjs';
test('both lockfiles must match all direct dependencies', () => {
  const pkg = { dependencies: { x: '1' }, devDependencies: { y: '2' } };
  assert.ok(manifestMatches(pkg, pkg, pkg));
  assert.ok(!manifestMatches(pkg, pkg, { ...pkg, dependencies: { x: '2' } }));
  assert.ok(!manifestMatches(pkg, { ...pkg, devDependencies: {} }, pkg));
});
test('missing local binaries are reported before launch', () => {
  assert.ok(missingTools(() => false).includes('vite'));
  assert.deepEqual(
    missingTools(() => true),
    [],
  );
});
import {
  selectPort,
  verifyOwner,
  matchingPage,
  phaseFor,
  pageFor,
  system32,
} from './agent-dev/session.mjs';
import { createServer } from 'node:http';
test('Windows utilities never fall back to PATH', (t) => {
  const previous = process.env.SystemRoot;
  t.after(() => {
    if (previous === undefined) delete process.env.SystemRoot;
    else process.env.SystemRoot = previous;
  });
  process.env.SystemRoot = 'D:\\Windows';
  assert.equal(system32('netstat.exe'), 'D:\\Windows\\System32\\netstat.exe');
  process.env.SystemRoot = 'relative';
  assert.throws(() => system32('taskkill.exe'));
});
test('debug discovery refuses redirects and malformed ports', async (t) => {
  let requests = 0;
  const server = createServer((req, res) => {
    requests++;
    res.writeHead(302, { Location: '/redirected' }).end();
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  assert.equal(await pageFor({ port: '9222@remote' }), null);
  assert.equal(await pageFor({ port: server.address().port }), null);
  assert.equal(requests, 1);
});
test('foreign listener rejected or skipped, including unrelated loopback family', () => {
  assert.throws(() => selectPort(9222, new Set([9222]), true));
  assert.equal(selectPort(9222, new Set([9222])), 9223);
});
const session = { pid: 1, born: 'a', id: 'launch', port: 9223, vite: 1420, mode: 'sandbox' };
const processes = [
  { pid: 1, parent: 0, born: 'a', exe: process.execPath, command: 'tauri.js launch.json' },
  { pid: 2, parent: 1, born: 'b', exe: 'app', command: '' },
  { pid: 3, parent: 2, born: 'c', exe: 'webview', command: '--user-data-dir="profile\\EBWebView"' },
  { pid: 4, parent: 1, born: 'd', exe: 'vite', command: '' },
];
const ports = [
  { port: 9223, pid: 3, local: true },
  { port: 1420, pid: 4, local: true },
];
const policy = { config: 'launch.json', app: 'app', profile: 'profile', cli: 'tauri.js' };
test('verify both listener trees, PID birth, app and profile', () => {
  const check = (s, p, l) => verifyOwner(s, { processes: p, ports: l }, policy);
  assert.equal(check(session, processes, ports), 'ready');
  assert.equal(check({ ...session, born: 'old' }, processes, ports), 'foreign');
  assert.equal(
    check(session, processes, [...ports, { port: 9223, pid: 9, local: true }]),
    'foreign',
  );
  assert.equal(
    check(
      session,
      processes.map((p) => (p.pid === 3 ? { ...p, command: 'other' } : p)),
      ports,
    ),
    'foreign',
  );
  assert.equal(check(session, processes, []), 'starting');
  assert.equal(check(session, [], []), 'stale');
});
test('late page requires exact origin and a live CDP page', () => {
  assert.equal(matchingPage([], session), undefined);
  assert.equal(matchingPage([{ url: 'http://localhost:1420.evil/' }], session), undefined);
  const page = {
    type: 'page',
    url: 'http://localhost:1420/',
    webSocketDebuggerUrl: 'ws://localhost:9223/devtools/page/123',
  };
  assert.equal(matchingPage([page], session), page);
  for (const webSocketDebuggerUrl of [
    'ws://remote:9223/devtools/page/123',
    'ws://localhost:9224/devtools/page/123',
    'ws://user@localhost:9223/devtools/page/123',
    'ws://localhost:9223/devtools/page/../browser/123',
    'ws://localhost:9223/devtools/page/123?extra',
    'invalid',
  ])
    assert.equal(matchingPage([{ ...page, webSocketDebuggerUrl }], session), undefined);
  assert.equal(phaseFor('Compiling a crate'), 'building');
});
import { parseListeners, validId } from './agent-dev/session.mjs';
test('socket discovery includes IPv6 and wildcard bindings, ignores connected sockets', () => {
  const rows = parseListeners(
    ' TCP    [::1]:9222  [::]:0 LISTENING 41\r\n TCP   0.0.0.0:1420 0.0.0.0:0 ABHOEREN 3\n TCP 127.0.0.1:1421 127.0.0.1:4444 ESTABLISHED 9',
  );
  assert.deepEqual(rows, [
    { local: true, pid: 41, port: 9222 },
    { local: false, pid: 3, port: 1420 },
  ]);
});
test('legacy and traversal identifiers cannot select launch files', () => {
  for (const bad of ['../state', null, '', 'old']) assert.equal(validId(bad), false);
});
test('PID reuse in ancestry, wildcard exposure and orphaned listeners fail closed', () => {
  for (const snapshot of [
    { processes: processes.map((p) => (p.pid === 2 ? { ...p, born: 'z' } : p)), ports },
    { processes, ports: ports.map((l) => ({ ...l, local: false })) },
    { processes: [], ports },
  ])
    assert.equal(verifyOwner(session, snapshot, policy), 'foreign');
});
import { lease } from './agent-dev/session.mjs';
test('concurrent worktrees cannot claim the same unbound port', async () => {
  const name = 'test-' + process.pid;
  const free = await lease(name);
  try {
    await assert.rejects(lease(name), { code: 'EADDRINUSE' });
  } finally {
    free();
  }
  const again = await lease(name);
  again();
});
import {
  realpathSync,
  mkdtempSync,
  writeFileSync,
  mkdirSync,
  rmSync,
  existsSync,
  symlinkSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { randomUUID } from 'node:crypto';
import { pruneHistory } from './agent-dev/resources.mjs';
test('retention is dry-run first and never follows links or removes active, recent or foreign artifacts', (t) => {
  const dir = realpathSync.native(mkdtempSync(join(tmpdir(), 'fenmark-retention-')));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const owned = randomUUID(),
    foreign = randomUUID(),
    recent = randomUUID();
  const file = (id) => join(dir, id + '.json');
  const put = (id, root, finished) =>
    writeFileSync(file(id), JSON.stringify({ id, root, finished }));
  put(owned, 'local', 1);
  put(recent, 'local', Date.now());
  put(foreign, 'other', 1);
  const sibling = join(dir, 'sibling');
  mkdirSync(sibling);
  symlinkSync(sibling, file(randomUUID()), 'junction');
  const run = (apply, active) => pruneHistory(dir, { root: 'local', days: 7, apply, active });
  assert.deepEqual(run(false), [owned]);
  assert.ok(existsSync(file(owned)));
  assert.deepEqual(run(true, owned), []);
  assert.deepEqual(run(true), [owned]);
  assert.ok(
    !existsSync(file(owned)) &&
      existsSync(file(foreign)) &&
      existsSync(file(recent)) &&
      existsSync(sibling),
  );
});
import { withIPC } from './agent-dev/ipc.mjs';
test('IPC control holds the selected side, fails once, and restores fetch on error', async () => {
  for (const mode of ['request', 'response', 'fail']) {
    let calls = 0;
    const original = async () => {
      calls++;
      return new Response('synthetic marker');
    };
    const page = { evaluate: (fn, arg) => fn(arg) };
    globalThis.window = { fetch: original };
    try {
      const evidence = await withIPC(
        page,
        'search_entries',
        mode,
        async (control) => {
          const result = window.fetch('http://ipc.localhost/search_entries', { body: 'private' });
          await control.wait();
          assert.equal(calls, mode === 'response' ? 1 : 0);
          await control.release();
          assert.equal(
            (await result).headers.get('Tauri-Response'),
            mode === 'fail' ? 'error' : null,
          );
          await window.fetch('http://ipc.localhost/search_entries');
        },
        2,
      );
      assert.equal(window.fetch, original);
      assert.ok(!JSON.stringify(evidence).includes('private'));
      assert.equal(calls, mode === 'fail' ? 1 : 2);
      await assert.rejects(
        withIPC(page, 'save_entry', mode, async () => {
          throw Error('interrupted');
        }),
        /interrupted/,
      );
      assert.equal(window.fetch, original);
      await assert.rejects(
        withIPC(page, 'save_entry', mode, (control) => control.wait(5)),
        /timeout/,
      );
      assert.equal(window.fetch, original);
    } finally {
      delete globalThis.window;
    }
  }
});
test('an orphaned app prevents disposal even after its sockets close', () => {
  assert.equal(
    verifyOwner(session, { processes: processes.slice(1), ports: [] }, policy),
    'foreign',
  );
});
test('a different WebView profile with the same prefix cannot establish ownership', () => {
  const other = processes.map((p) =>
    p.pid === 3 ? { ...p, command: '--user-data-dir="profile-other\\EBWebView"' } : p,
  );
  assert.equal(verifyOwner(session, { processes: other, ports }, policy), 'foreign');
});

test('hidden console can own both listener trees only through the live launcher', () => {
  const consoleHost = { ...processes[0], command: 'console.mjs tauri.js launch.json launch' };
  const tauri = { ...processes[0], pid: 5, parent: 1 };
  const children = processes.slice(1).map((p) => (p.parent === 1 ? { ...p, parent: 5 } : p));
  const check = (leader) =>
    verifyOwner(session, { processes: [leader, tauri, ...children], ports }, policy);
  assert.equal(check(consoleHost), 'ready');
  assert.equal(
    check({ ...consoleHost, command: 'console.mjs tauri.js other.json launch' }),
    'foreign',
  );
  assert.equal(check({ ...consoleHost, born: 'later' }), 'foreign');
  assert.equal(
    verifyOwner(session, { processes: [consoleHost, ...children], ports }, policy),
    'foreign',
  );
});
