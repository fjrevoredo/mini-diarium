import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

import {
  createSizeFetcher,
  forEachConcurrent,
  generateSources,
  withRetry,
} from '../flatpak/generate-node-sources.mjs';

const NO_CACHE = join(tmpdir(), 'mini-diarium-no-such-npm-cache');
const FAST = { baseDelayMs: 0 };
const sha512Hex = (n) => String(n).padStart(128, '0');
const urlOf = (n) => `https://registry.example/pkg-${n}.tgz`;

function lockWith(count) {
  const packages = { '': { name: 'root' } };
  for (let n = 1; n <= count; n += 1) {
    packages[`node_modules/pkg-${n}`] = {
      version: `1.0.${n}`,
      resolved: urlOf(n),
      integrity: `sha512-${Buffer.from(sha512Hex(n), 'hex').toString('base64')}`,
    };
  }
  return { packages };
}

const transient = (code = 'ECONNRESET') => Object.assign(new Error(code), { code });

/** Sizes recorded in the generated npm cache index entries, in output order. */
const indexSizes = (sources) =>
  sources
    .filter((s) => s.type === 'inline')
    .map((s) => JSON.parse(s.contents.split('\t')[1]).size);

test('output follows the lockfile order when requests complete out of order', async () => {
  const lock = lockWith(12);
  const sizeOf = (url) => 1000 + Number(/pkg-(\d+)/.exec(url)[1]);
  const completed = [];

  const sequential = await generateSources(lock, NO_CACHE, {
    fetchSize: async (url) => sizeOf(url),
    concurrency: 1,
  });
  const concurrent = await generateSources(lock, NO_CACHE, {
    fetchSize: async (url) => {
      await delay((1013 - sizeOf(url)) * 4);
      completed.push(url);
      return sizeOf(url);
    },
    concurrency: 12,
  });

  assert.notEqual(completed[0], urlOf(1), 'the test must complete requests out of order');
  assert.equal(JSON.stringify(concurrent), JSON.stringify(sequential));
  assert.deepEqual(
    concurrent.filter((s) => s.type === 'file').map((s) => s.url),
    Array.from({ length: 12 }, (_, i) => urlOf(i + 1)),
  );
  assert.deepEqual(
    indexSizes(concurrent),
    Array.from({ length: 12 }, (_, i) => 1001 + i),
  );
});

test('a transient failure is retried and the result is used', async () => {
  for (const error of [transient(), Object.assign(new Error('503'), { statusCode: 503 })]) {
    let calls = 0;
    const sources = await generateSources(lockWith(1), NO_CACHE, {
      fetchSize: async () => {
        calls += 1;
        if (calls < 3) throw error;
        return 42;
      },
      retry: FAST,
    });
    assert.equal(calls, 3);
    assert.deepEqual(indexSizes(sources), [42]);
  }
});

test('generation fails with the original error after the last attempt', async () => {
  const error = transient('ETIMEDOUT');
  let calls = 0;
  await assert.rejects(
    generateSources(lockWith(1), NO_CACHE, {
      fetchSize: async () => {
        calls += 1;
        throw error;
      },
      retry: FAST,
    }),
    error,
  );
  assert.equal(calls, 3);
});

test('a permanent failure is not retried', async () => {
  let calls = 0;
  await assert.rejects(
    withRetry(async () => {
      calls += 1;
      throw Object.assign(new Error('not found'), { statusCode: 404 });
    }, FAST),
    /not found/,
  );
  assert.equal(calls, 1);
});

test('forEachConcurrent respects the limit and stops after a failure', async () => {
  let active = 0;
  let peak = 0;
  await forEachConcurrent([1, 2, 3, 4, 5, 6, 7], 3, async () => {
    active += 1;
    peak = Math.max(peak, active);
    await delay(2);
    active -= 1;
  });
  assert.equal(peak, 3);

  const started = [];
  await assert.rejects(
    forEachConcurrent([1, 2, 3, 4], 1, async (item) => {
      started.push(item);
      if (item === 2) throw new Error('stop');
    }),
    /stop/,
  );
  assert.deepEqual(started, [1, 2]);

  await assert.rejects(forEachConcurrent([1], Number.NaN, async () => {}), /Invalid concurrency/);
});

test('a tarball already in the npm cache is measured without a request', async (t) => {
  const cache = mkdtempSync(join(tmpdir(), 'mini-diarium-npm-cache-'));
  t.after(() => rmSync(cache, { recursive: true, force: true }));
  const hex = sha512Hex(1);
  const file = join(
    cache, '_cacache', 'content-v2', 'sha512', hex.slice(0, 2), hex.slice(2, 4), hex.slice(4),
  );
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, 'x'.repeat(77));

  const sources = await generateSources(lockWith(1), cache, {
    fetchSize: async () => assert.fail('no request expected'),
  });
  assert.deepEqual(indexSizes(sources), [77]);
});

async function serve(t, handler) {
  let connections = 0;
  const server = http.createServer(handler);
  server.on('connection', () => {
    connections += 1;
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });
  return { base: `http://127.0.0.1:${server.address().port}`, connections: () => connections };
}

test('the size fetcher reuses connections when the server gives no length for HEAD', async (t) => {
  const { base, connections } = await serve(t, (request, response) => {
    if (request.method === 'HEAD') {
      response.end();
      return;
    }
    const size = Number(request.url.slice(1));
    response.writeHead(200, { 'content-length': size });
    response.end(Buffer.alloc(size));
  });
  const fetchSize = createSizeFetcher(http);
  const expected = Array.from({ length: 40 }, (_, i) => 100_000 + i);
  const sizes = [];

  await forEachConcurrent(expected, 4, async (size) => {
    sizes.push(await fetchSize(`${base}/${size}`));
  });

  assert.deepEqual(sizes.sort((a, b) => a - b), expected);
  assert.ok(connections() <= 8, `expected at most 8 connections, got ${connections()}`);
});

test('the size fetcher follows redirects and reports HTTP errors and cut bodies', async (t) => {
  const { base } = await serve(t, (request, response) => {
    if (request.url === '/moved') response.writeHead(302, { location: '/file' }).end();
    else if (request.url === '/file') response.end('x'.repeat(77));
    else if (request.url === '/cut') {
      response.writeHead(200, { 'content-length': 100 });
      response.write('x', () => response.destroy());
    } else response.writeHead(503).end();
  });
  const fetchSize = createSizeFetcher(http);

  assert.equal(await fetchSize(`${base}/moved`), 77);
  await assert.rejects(fetchSize(`${base}/down`), { statusCode: 503 });
  await assert.rejects(fetchSize(`${base}/cut`), { code: 'ECONNRESET' });
});
