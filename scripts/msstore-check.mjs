#!/usr/bin/env node
/**
 * Queries the Microsoft Partner Center Submission API (v1.0) to check for a
 * pending submission and read the currently live package version(s).
 *
 * Security / privacy:
 *   - Never prints tokens, client secrets, or Partner Center `fileUploadUrl`s.
 *   - Fails closed if the API response is malformed or ambiguous.
 *
 * Usage:
 *   node scripts/msstore-check.mjs [--fail-on-pending] [--json]
 *
 * Required environment variables:
 *   PARTNER_CENTER_TENANT_ID
 *   PARTNER_CENTER_CLIENT_ID
 *   PARTNER_CENTER_CLIENT_SECRET
 *   MSSTORE_PRODUCT_ID
 */

import { pathToFileURL } from 'node:url';

const RESOURCE = 'https://manage.devcenter.microsoft.com';
const API_BASE = `${RESOURCE}/v1.0/my/applications`;
const TENANT_ID_RE = /^[0-9a-fA-F-]{36}$|^[A-Za-z0-9.-]{1,128}$/;
const PRODUCT_ID_RE = /^[A-Za-z0-9]{8,24}$/;
const SUBMISSION_ID_RE = /^\d{1,32}$/;

function assertId(name, value, pattern) {
  if (typeof value !== 'string' || !pattern.test(value)) {
    throw new Error(`Invalid ${name} format`);
  }
  return value;
}

async function safeParseJson(res, label) {
  try {
    return await res.json();
  } catch {
    // Never include the raw response body in the error message (may contain tokens or URLs).
    throw new Error(`${label} returned a non-JSON response (HTTP ${res.status})`);
  }
}

/**
 * Pure parser for the GET /applications/{id} response.
 * Extracts only the pending state and published submission ID; drops everything else.
 */
export function parseApplicationResponse(data, expectedProductId) {
  if (!data || typeof data !== 'object' || Array.isArray(data)) {
    throw new Error('Partner Center application response is not a JSON object');
  }
  if (typeof data.id !== 'string' || !data.id.trim()) {
    throw new Error('Partner Center application response is missing a valid id');
  }
  if (expectedProductId && data.id !== expectedProductId) {
    throw new Error(`Partner Center returned unexpected product id (${data.id})`);
  }

  let hasPending;
  let pendingSubmissionId = null;
  if (data.pendingApplicationSubmission == null) {
    hasPending = false;
  } else if (
    typeof data.pendingApplicationSubmission === 'object' &&
    !Array.isArray(data.pendingApplicationSubmission) &&
    typeof data.pendingApplicationSubmission.id === 'string' &&
    data.pendingApplicationSubmission.id.trim() !== ''
  ) {
    hasPending = true;
    pendingSubmissionId = data.pendingApplicationSubmission.id.trim();
  } else {
    throw new Error('Partner Center pendingApplicationSubmission field is ambiguous');
  }

  let publishedSubmissionId = null;
  if (data.lastPublishedApplicationSubmission != null) {
    if (
      typeof data.lastPublishedApplicationSubmission === 'object' &&
      !Array.isArray(data.lastPublishedApplicationSubmission) &&
      typeof data.lastPublishedApplicationSubmission.id === 'string' &&
      data.lastPublishedApplicationSubmission.id.trim() !== ''
    ) {
      publishedSubmissionId = data.lastPublishedApplicationSubmission.id.trim();
    } else {
      throw new Error('Partner Center lastPublishedApplicationSubmission field is ambiguous');
    }
  }

  return {
    productId: data.id,
    hasPending,
    pendingSubmissionId,
    publishedSubmissionId,
  };
}

/**
 * Pure parser for GET /applications/{id}/submissions/{submissionId}.
 * Extracts ONLY package versions and submission status; discards fileUploadUrl and all other fields.
 */
export function parseSubmissionVersions(data) {
  if (!data || typeof data !== 'object' || Array.isArray(data)) {
    throw new TypeError('Partner Center submission response is not a JSON object');
  }
  const packages = data.applicationPackages;
  if (!Array.isArray(packages)) {
    throw new Error('Partner Center submission response is missing applicationPackages array');
  }

  const versions = [];
  for (const pkg of packages) {
    if (pkg && typeof pkg === 'object' && typeof pkg.version === 'string' && pkg.version.trim()) {
      const v = pkg.version.trim();
      if (!versions.includes(v)) versions.push(v);
    }
  }

  if (versions.length === 0) {
    throw new Error('Partner Center published submission contained no package versions');
  }

  const status = typeof data.status === 'string' && data.status.trim() ? data.status.trim() : null;
  return { status, liveVersions: versions };
}

/**
 * Formats a strictly filtered summary object and asserts no upload URL or SAS token can leak.
 */
export function formatSafeOutput(summary, asJson = false) {
  const safe = {
    productId: String(summary.productId),
    hasPending: Boolean(summary.hasPending),
    pendingSubmissionId: summary.pendingSubmissionId ? String(summary.pendingSubmissionId) : null,
    publishedSubmissionId: summary.publishedSubmissionId ? String(summary.publishedSubmissionId) : null,
    liveVersions: Array.isArray(summary.liveVersions) ? summary.liveVersions.map(String) : [],
  };

  const pendingLabel = safe.hasPending ? `YES (id=${safe.pendingSubmissionId})` : 'none';
  const versionsLabel = safe.liveVersions.length ? safe.liveVersions.join(', ') : 'none';
  const text = asJson
    ? JSON.stringify(safe)
    : [
        `Product ID: ${safe.productId}`,
        `Pending submission: ${pendingLabel}`,
        `Live package version(s): ${versionsLabel}`,
      ].join('\n');

  if (/fileUploadUrl|blob\.core\.windows\.net|[?&]sig=/i.test(text)) {
    throw new Error('Refusing to emit output containing a restricted upload URL or signature');
  }
  return text;
}

export async function fetchAccessToken({ tenantId, clientId, clientSecret, fetchImpl = fetch }) {
  const safeTenantId = assertId('PARTNER_CENTER_TENANT_ID', tenantId, TENANT_ID_RE);
  const tokenUrl = new URL(`/${safeTenantId}/oauth2/token`, 'https://login.microsoftonline.com');
  const body = new URLSearchParams({
    grant_type: 'client_credentials',
    client_id: clientId,
    client_secret: clientSecret,
    resource: RESOURCE,
  });

  const res = await fetchImpl(tokenUrl.toString(), {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: body.toString(),
    redirect: 'error',
  });

  if (!res.ok) {
    throw new Error(`Azure AD token request failed with HTTP ${res.status}`);
  }
  const json = await safeParseJson(res, 'Azure AD token endpoint');
  if (typeof json?.access_token !== 'string' || !json.access_token) {
    throw new Error('Azure AD token response did not include an access_token');
  }
  return json.access_token;
}

export async function checkPartnerCenter({
  tenantId,
  clientId,
  clientSecret,
  productId,
  fetchImpl = fetch,
}) {
  for (const [name, value] of [
    ['PARTNER_CENTER_TENANT_ID', tenantId],
    ['PARTNER_CENTER_CLIENT_ID', clientId],
    ['PARTNER_CENTER_CLIENT_SECRET', clientSecret],
    ['MSSTORE_PRODUCT_ID', productId],
  ]) {
    if (!value || !String(value).trim()) {
      throw new Error(`Missing required environment variable: ${name}`);
    }
  }

  const safeProductId = assertId('MSSTORE_PRODUCT_ID', productId, PRODUCT_ID_RE);
  const token = await fetchAccessToken({ tenantId, clientId, clientSecret, fetchImpl });
  const headers = { Authorization: `Bearer ${token}`, Accept: 'application/json' };

  const appUrl = new URL(`/v1.0/my/applications/${safeProductId}`, RESOURCE);
  const appRes = await fetchImpl(appUrl.toString(), {
    method: 'GET',
    headers,
    redirect: 'error',
  });
  if (!appRes.ok) {
    throw new Error(`Partner Center GET application failed with HTTP ${appRes.status}`);
  }
  const appInfo = parseApplicationResponse(
    await safeParseJson(appRes, 'Partner Center application endpoint'),
    safeProductId,
  );

  let liveVersions = [];
  if (appInfo.publishedSubmissionId) {
    const safeSubId = assertId('publishedSubmissionId', appInfo.publishedSubmissionId, SUBMISSION_ID_RE);
    const subUrl = new URL(
      `/v1.0/my/applications/${safeProductId}/submissions/${safeSubId}`,
      RESOURCE,
    );
    const subRes = await fetchImpl(subUrl.toString(), {
      method: 'GET',
      headers,
      redirect: 'error',
    });
    if (!subRes.ok) {
      throw new Error(`Partner Center GET published submission failed with HTTP ${subRes.status}`);
    }
    const parsedSub = parseSubmissionVersions(
      await safeParseJson(subRes, 'Partner Center submission endpoint'),
    );
    liveVersions = parsedSub.liveVersions;
  }

  return {
    ...appInfo,
    liveVersions,
  };
}

function sanitizeLogValue(value) {
  return String(value).replace(/[\r\n]/g, ' ');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = new Set(process.argv.slice(2));
  if (args.has('--help')) {
    console.log('Usage: msstore-check.mjs [--fail-on-pending] [--json]');
    process.exit(0);
  }
  const failOnPending = args.has('--fail-on-pending');
  const asJson = args.has('--json');

  try {
    const summary = await checkPartnerCenter({
      tenantId: process.env.PARTNER_CENTER_TENANT_ID,
      clientId: process.env.PARTNER_CENTER_CLIENT_ID,
      clientSecret: process.env.PARTNER_CENTER_CLIENT_SECRET,
      productId: process.env.MSSTORE_PRODUCT_ID,
    });
    const outputLines = formatSafeOutput(summary, asJson).split('\n');
    for (const line of outputLines) {
      console.log(sanitizeLogValue(line));
    }
    if (failOnPending && summary.hasPending) {
      const pendingId = sanitizeLogValue(summary.pendingSubmissionId ?? 'unknown');
      console.error(
        `::error::Pending Microsoft Store submission detected (id=${pendingId}). Resolve or delete it in Partner Center before publishing.`,
      );
      process.exitCode = 1;
    }
  } catch (error) {
    const message = sanitizeLogValue(error instanceof Error ? error.message : String(error));
    console.error(`::error::${message}`);
    process.exitCode = 1;
  }
}
