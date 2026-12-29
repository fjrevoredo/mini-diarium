import assert from 'node:assert/strict';
import test from 'node:test';
import {
  checkPartnerCenter,
  formatSafeOutput,
  parseApplicationResponse,
  parseSubmissionVersions,
} from './msstore-check.mjs';

test('parseApplicationResponse detects clean state and pending submission', () => {
  const clean = parseApplicationResponse(
    {
      id: '9PJFTX44ZS43',
      pendingApplicationSubmission: null,
      lastPublishedApplicationSubmission: { id: '1152921505699123456', resourceLocation: 'ignored' },
      fileUploadUrl: 'https://secret.blob.core.windows.net/upload?sig=TOPSECRET',
    },
    '9PJFTX44ZS43',
  );
  assert.deepEqual(clean, {
    productId: '9PJFTX44ZS43',
    hasPending: false,
    pendingSubmissionId: null,
    publishedSubmissionId: '1152921505699123456',
  });

  const pending = parseApplicationResponse(
    {
      id: '9PJFTX44ZS43',
      pendingApplicationSubmission: { id: '1152921505699999999' },
      lastPublishedApplicationSubmission: { id: '1152921505699123456' },
    },
    '9PJFTX44ZS43',
  );
  assert.equal(pending.hasPending, true);
  assert.equal(pending.pendingSubmissionId, '1152921505699999999');
});

test('parseApplicationResponse fails closed on mismatched or ambiguous fields', () => {
  assert.throws(() => parseApplicationResponse(null, '9PJFTX44ZS43'), /not a JSON object/);
  assert.throws(
    () => parseApplicationResponse({ id: 'WRONG' }, '9PJFTX44ZS43'),
    /unexpected product id/,
  );
  assert.throws(
    () => parseApplicationResponse({ id: '9PJFTX44ZS43', pendingApplicationSubmission: {} }, '9PJFTX44ZS43'),
    /ambiguous/,
  );
  assert.throws(
    () =>
      parseApplicationResponse(
        { id: '9PJFTX44ZS43', pendingApplicationSubmission: null, lastPublishedApplicationSubmission: 'bad' },
        '9PJFTX44ZS43',
      ),
    /ambiguous/,
  );
});

test('parseSubmissionVersions extracts live versions and strips fileUploadUrl', () => {
  const parsed = parseSubmissionVersions({
    status: 'Published',
    fileUploadUrl: 'https://ingestion.blob.core.windows.net/pkg?sig=SECRET',
    applicationPackages: [
      { version: '0.12.0.0', fileName: 'app.msix' },
      { version: '0.12.0.0', fileName: 'app-dup.msix' },
      { version: '0.11.0.0', fileName: 'old.msix' },
    ],
  });
  assert.deepEqual(parsed, {
    status: 'Published',
    liveVersions: ['0.12.0.0', '0.11.0.0'],
  });
  assert.equal(JSON.stringify(parsed).includes('https://'), false);
  assert.equal(JSON.stringify(parsed).includes('sig='), false);
  assert.equal(JSON.stringify(parsed).includes('fileUploadUrl'), false);

  assert.throws(() => parseSubmissionVersions({ applicationPackages: [] }), /no package versions/);
  assert.throws(() => parseSubmissionVersions({}), /missing applicationPackages/);
});

test('formatSafeOutput emits only filtered fields and blocks upload URLs', () => {
  const text = formatSafeOutput({
    productId: '9PJFTX44ZS43',
    hasPending: false,
    pendingSubmissionId: null,
    publishedSubmissionId: '123',
    liveVersions: ['0.12.0.0'],
  });
  assert.match(text, /Pending submission: none/);
  assert.match(text, /Live package version\(s\): 0\.12\.0\.0/);

  assert.throws(
    () =>
      formatSafeOutput({
        productId: '9PJFTX44ZS43',
        hasPending: true,
        pendingSubmissionId: 'https://x.blob.core.windows.net/a?sig=123',
        publishedSubmissionId: null,
        liveVersions: [],
      }),
    /Refusing to emit/,
  );
});

test('checkPartnerCenter queries token, app, and published submission without leaking secrets', async () => {
  const calls = [];
  const fetchImpl = async (url, init) => {
    calls.push({ url, method: init.method });
    if (url.includes('/oauth2/token')) {
      return { ok: true, status: 200, json: async () => ({ access_token: 'tok-secret' }) };
    }
    if (url.endsWith('/applications/9PJFTX44ZS43')) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          id: '9PJFTX44ZS43',
          pendingApplicationSubmission: null,
          lastPublishedApplicationSubmission: { id: '1152921505699123456' },
        }),
      };
    }
    if (url.endsWith('/applications/9PJFTX44ZS43/submissions/1152921505699123456')) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          status: 'Published',
          fileUploadUrl: 'https://ingestion.blob.core.windows.net/secret?sig=abc',
          applicationPackages: [{ version: '0.12.0.0' }],
        }),
      };
    }
    throw new Error(`Unexpected URL: ${url}`);
  };

  const result = await checkPartnerCenter({
    tenantId: 'tenant-1',
    clientId: 'client-1',
    clientSecret: 'secret-1',
    productId: '9PJFTX44ZS43',
    fetchImpl,
  });

  assert.equal(calls.length, 3);
  assert.equal(result.hasPending, false);
  assert.deepEqual(result.liveVersions, ['0.12.0.0']);
  const serialized = formatSafeOutput(result, true);
  assert.equal(serialized.includes('tok-secret'), false);
  assert.equal(serialized.includes('secret-1'), false);
  assert.equal(serialized.includes('fileUploadUrl'), false);
  assert.equal(serialized.includes('https://'), false);
  assert.equal(serialized.includes('sig='), false);
});

test('checkPartnerCenter rejects invalid IDs and hides malformed JSON bodies', async () => {
  await assert.rejects(
    () =>
      checkPartnerCenter({
        tenantId: 'tenant-1',
        clientId: 'client-1',
        clientSecret: 'secret-1',
        productId: '../evil',
        fetchImpl: async () => {
          throw new Error('should not fetch');
        },
      }),
    /Invalid MSSTORE_PRODUCT_ID format/,
  );

  await assert.rejects(
    () =>
      checkPartnerCenter({
        tenantId: 'tenant-1',
        clientId: 'client-1',
        clientSecret: 'secret-1',
        productId: '9PJFTX44ZS43',
        fetchImpl: async () => ({
          ok: true,
          status: 200,
          json: async () => {
            throw new SyntaxError('Unexpected token "eyJSECRET_TOKEN"');
          },
        }),
      }),
    (err) => {
      assert.match(err.message, /non-JSON response/);
      assert.equal(err.message.includes('SECRET_TOKEN'), false);
      return true;
    },
  );
});
