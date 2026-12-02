import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { expectedAssets, verifyChecksum, pageLinks, linksTo, releaseBodyMatches } from './release-verify.mjs';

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

test('requires an exact anchor target on the legacy domain', () => {
  assert.ok(linksTo('<a class="button" href="https://fenmark.app/">Go to fenmark.app</a>', 'https://fenmark.app/'));
  assert.ok(!linksTo('<a href="https://fenmark.app.evil.example/">Go</a>', 'https://fenmark.app/'));
  assert.ok(!linksTo('<a href="https://evil.example/?u=https://fenmark.app/">Go</a>', 'https://fenmark.app/'));
  assert.ok(!linksTo('<link rel="canonical" href="https://fenmark.app/" />', 'https://fenmark.app/'));
});

test('allows only the matching SourceForge badge after the tagged notes', () => {
  const notes = '## Release notes\n\nUpdate recommended.';
  const badge = '[![Download Mini-Diarium](https://a.fsdn.com/con/app/sf-download-button)](https://sourceforge.net/projects/mini-diarium/files/v0.9.0/)';
  assert.ok(releaseBodyMatches(notes, `${notes}\n`, 'v0.9.0'));
  assert.ok(releaseBodyMatches(`${notes}\n\n\n${badge}`, notes, 'v0.9.0'));
  assert.ok(!releaseBodyMatches(`${notes}\n\n${badge}`, notes, 'v0.8.1'));
  assert.ok(!releaseBodyMatches(`${notes}\n\nOther changes`, notes, 'v0.9.0'));
});
