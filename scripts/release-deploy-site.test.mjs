import test from 'node:test';
import assert from 'node:assert/strict';
import { deployTarget, triggerDeploy, waitForVersion } from './release-deploy-site.mjs';

const url = 'https://panel.example/api/v1/deploy?uuid=app1';
const token = 'secret-value';
const page = (version) => `<span class="app-version">${version}</span>` + ['windows.exe', 'macos.dmg', 'linux.AppImage']
  .map((suffix) => `<a href="https://github.com/fjrevoredo/mini-diarium/releases/download/v${version}/Mini-Diarium-${version}-${suffix}">`).join('');

test('accepts only a complete https deploy target and keeps values out of errors', () => {
  assert.deepEqual(deployTarget({ FENMARK_DEPLOY_URL: url, FENMARK_DEPLOY_TOKEN: token }), { url, token });
  for (const bad of [undefined, 'nonsense', url.replace('https', 'http'), 'https://panel.example/api/v1/deploy', 'https://panel.example/other?uuid=app1']) {
    assert.throws(() => deployTarget({ FENMARK_DEPLOY_URL: bad, FENMARK_DEPLOY_TOKEN: token }), (error) => !error.message.includes(token));
  }
  assert.throws(() => deployTarget({ FENMARK_DEPLOY_URL: url }), /required/);
});

test('sends the token without following redirects and returns the deployment ID', async () => {
  let call;
  const id = await triggerDeploy({ url, token }, async (...args) => { call = args; return Response.json({ deployments: [{ deployment_uuid: 'd1' }] }); });
  assert.equal(id, 'd1');
  assert.equal(call[0], url);
  assert.equal(call[1].headers.Authorization, `Bearer ${token}`);
  assert.equal(call[1].redirect, 'error');
});

test('fails on a refused request and on a response without a deployment', async () => {
  await assert.rejects(triggerDeploy({ url, token }, async () => new Response('', { status: 401 })), /401/);
  await assert.rejects(triggerDeploy({ url, token }, async () => Response.json({ deployments: [] })), /did not queue/);
});

test('waits through errors and the old version, then gives up at the limit', async () => {
  const answers = [() => { throw new Error('reset'); }, () => new Response(page('1.2.2')), () => new Response(page('1.2.3'))];
  let calls = 0;
  assert.equal(await waitForVersion('1.2.3', async () => answers[calls++](), { attempts: 5, delayMs: 0 }), true);
  assert.equal(calls, 3);
  assert.equal(await waitForVersion('1.2.3', async () => new Response(page('1.2.2')), { attempts: 2, delayMs: 0 }), false);
});
