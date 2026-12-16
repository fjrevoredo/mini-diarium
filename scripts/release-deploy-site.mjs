import { pathToFileURL } from 'node:url';
import { json } from './release-lib.mjs';
import { pageLinks } from './release-verify.mjs';

const SITE = 'https://fenmark.app/';

/** Reads the deploy target from the environment. Error text never contains a value. */
export function deployTarget(env) {
  const { FENMARK_DEPLOY_URL: url, FENMARK_DEPLOY_TOKEN: token } = env;
  if (!url || !token) throw new Error('FENMARK_DEPLOY_URL and FENMARK_DEPLOY_TOKEN are required');
  if (!URL.canParse(url)) throw new Error('FENMARK_DEPLOY_URL is not a valid URL');
  const { protocol, pathname, searchParams } = new URL(url);
  if (protocol !== 'https:' || pathname !== '/api/v1/deploy' || !searchParams.get('uuid')) {
    throw new Error('FENMARK_DEPLOY_URL must be https://<panel>/api/v1/deploy?uuid=<application>');
  }
  return { url, token };
}

/** Queues one deployment and returns its ID. A redirect is an error, so the token stays on the panel host. */
export async function triggerDeploy({ url, token }, fetchUrl) {
  const response = await fetchUrl(url, { method: 'POST', headers: { Authorization: `Bearer ${token}`, Accept: 'application/json' }, redirect: 'error' });
  if (!response.ok) throw new Error(`Coolify returned ${response.status}`);
  const id = (await response.json()).deployments?.[0]?.deployment_uuid;
  if (!id) throw new Error('Coolify did not queue a deployment');
  return id;
}

export function siteShowsVersion(html, version) {
  return html.includes(`<span class="app-version">${version}</span>`) && pageLinks(html, version);
}

export async function waitForVersion(version, fetchUrl, { attempts = 30, delayMs = 10_000 } = {}) {
  for (let attempt = 1; attempt <= attempts; attempt++) {
    try {
      const response = await fetchUrl(SITE, { cache: 'no-store' });
      if (response.status === 200 && siteShowsVersion(await response.text(), version)) return true;
    } catch {
      // The container swap can drop a connection; the next attempt decides.
    }
    if (attempt < attempts) await new Promise((resolve) => setTimeout(resolve, delayMs));
  }
  return false;
}

async function main() {
  const args = process.argv.slice(2);
  if (args.includes('--help')) { console.log('Usage: release-deploy-site.mjs --version X.Y.Z (needs FENMARK_DEPLOY_URL and FENMARK_DEPLOY_TOKEN)'); return; }
  const version = args[args.indexOf('--version') + 1];
  if (!/^\d+\.\d+\.\d+$/.test(version ?? '')) throw new Error('A version X.Y.Z is required');
  const target = deployTarget(process.env);
  // The page links to this release's files, which are public only after publication.
  if (json('gh', ['release', 'view', `v${version}`, '--json', 'isDraft']).isDraft) throw new Error(`v${version} is still a draft`);
  console.log(`Deployment queued: ${await triggerDeploy(target, fetch)}`);
  if (!(await waitForVersion(version, fetch))) throw new Error(`${SITE} does not show ${version}; read the deployment log in Coolify`);
  console.log(`PASS ${SITE} shows ${version}`);
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main().catch((error) => { console.error(error.message); process.exitCode = 1; });
