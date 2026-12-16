import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { expectedAssets, verifyChecksum, pageLinks, legacyRedirectProblems, releaseBodyMatches } from './release-verify.mjs';

test('checks exact asset names and SHA-256 content', () => {
  const assets = expectedAssets('1.2.3');
  assert.equal(assets.length, 5);
  const bytes = Buffer.from('fixture');
  const hash = createHash('sha256').update(bytes).digest('hex');
  assert.ok(verifyChecksum(`${hash}  ${assets[0]}\n`, assets[0], bytes));
  assert.ok(!verifyChecksum(`${hash}  ${assets[0]}\n`, assets[0], Buffer.from('changed')));
});

test('requires three version-pinned website links', () => {
  const html = ['windows.exe', 'macos.dmg', 'linux.AppImage'].map((s) => `<a href="https://github.com/fjrevoredo/mini-diarium/releases/download/v1.2.3/Mini-Diarium-1.2.3-${s}">`).join('');
  assert.ok(pageLinks(html, '1.2.3'));
  assert.ok(!pageLinks(html.replace('download/v1.2.3', 'latest/download'), '1.2.3'));
});

const legacyRedirects = {
  'https://mini-diarium.com/': [301, 'https://fenmark.app/'],
  'https://www.mini-diarium.com/': [301, 'https://fenmark.app/'],
  'https://mini-diarium.com/docs/?ref=x': [301, 'https://fenmark.app/docs/?ref=x'],
};

function fakeFetch(overrides = {}) {
  const responses = { ...legacyRedirects, ...overrides };
  return async (url, options) => {
    assert.equal(options.redirect, 'manual');
    const [status, location] = responses[url];
    return { status, headers: new Headers(location ? { location } : {}) };
  };
}

test('accepts exact permanent redirects from both legacy hosts', async () => {
  assert.deepEqual(await legacyRedirectProblems(fakeFetch()), []);
});

test('rejects a legacy redirect with a wrong status, target, or query', async () => {
  const broken = [
    ['https://mini-diarium.com/', [200, null]],
    ['https://mini-diarium.com/', [302, 'https://fenmark.app/']],
    ['https://www.mini-diarium.com/', [301, 'https://mini-diarium.com/']],
    ['https://mini-diarium.com/docs/?ref=x', [301, 'https://fenmark.app/docs/']],
  ];
  for (const [url, response] of broken) {
    const problems = await legacyRedirectProblems(fakeFetch({ [url]: response }));
    assert.equal(problems.length, 1);
    assert.ok(problems[0].startsWith(`${url} returned ${response[0]}`));
  }
});

test('allows only the matching SourceForge badge after the tagged notes', () => {
  const notes = '## Release notes\n\nUpdate recommended.';
  const badge = '[![Download Mini-Diarium](https://a.fsdn.com/con/app/sf-download-button)](https://sourceforge.net/projects/mini-diarium/files/v0.9.0/)';
  assert.ok(releaseBodyMatches(notes, `${notes}\n`, 'v0.9.0'));
  assert.ok(releaseBodyMatches(`${notes}\n\n\n${badge}`, notes, 'v0.9.0'));
  const renamedBadge = badge.replace(/!\[[^\]]*\]/, '![Download Fenmark (formerly Mini Diarium)]');
  assert.notEqual(renamedBadge, badge);
  assert.ok(releaseBodyMatches(`${notes}\n\n\n${renamedBadge}`, notes, 'v0.9.0'));
  assert.ok(!releaseBodyMatches(`${notes}\n\n\n${renamedBadge}\n\nOther changes`, notes, 'v0.9.0'));
  assert.ok(!releaseBodyMatches(`${notes}\n\n${badge}`, notes, 'v0.8.1'));
  assert.ok(!releaseBodyMatches(`${notes}\n\nOther changes`, notes, 'v0.9.0'));
});
