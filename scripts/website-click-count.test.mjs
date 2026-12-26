import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const read = (path) => readFileSync(new URL(`../website/${path}`, import.meta.url), 'utf8');
const script = read('js/main.js');
const homepage = read('index.html');
const nginx = read('nginx.conf');

/** Runs the site script on an empty page and returns the signals it sends. */
function openPage(search) {
  const sent = [];
  const listeners = {};
  const document = {
    getElementById: () => null,
    querySelector: () => null,
    querySelectorAll: () => [],
    addEventListener: (type, listener) => (listeners[type] ??= []).push(listener),
  };
  const window = { location: { search }, matchMedia: () => ({ matches: false }) };
  const navigator = { sendBeacon: (url) => sent.push(url) };
  vm.runInNewContext(script, { document, window, navigator, URLSearchParams });
  const click = (href, type = 'click', button = 0) =>
    listeners[type].forEach((listener) =>
      listener({ button, target: { closest: () => (href ? { href } : null) } }),
    );
  return { sent, click };
}

const names = (group) => nginx.match(new RegExp(`\\(\\?<${group}>([^)]+)\\)`))[1].split('|');
const accepted = new RegExp(
  `^/count/(${names('click_target').join('|')})/(${names('click_source').join('|')})$`,
);
const downloadLinks = [...homepage.matchAll(/<a[^>]*href="([^"]+)"/g)]
  .map((match) => match[1])
  .filter((href) => /releases|apps\.microsoft|sourceforge/.test(href));

test('each download link on the homepage sends one signal that nginx accepts', () => {
  assert.ok(downloadLinks.length >= 6);
  const seen = new Set();
  for (const href of downloadLinks) {
    const page = openPage('');
    page.click(href);
    assert.equal(page.sent.length, 1, href);
    assert.match(page.sent[0], accepted);
    seen.add(page.sent[0]);
  }
  assert.deepEqual(
    [...seen].sort(),
    ['linux', 'macos', 'releases', 'sourceforge', 'store', 'windows'].map(
      (n) => `/count/${n}/direct`,
    ),
  );
});

test('each channel address counts the visit and names the source of the click', () => {
  for (const channel of names('channel')) {
    const page = openPage(`?from=${channel}`);
    page.click(downloadLinks.find((href) => href.endsWith('.exe')));
    assert.deepEqual(page.sent, [`/count/visit/${channel}`, `/count/windows/${channel}`]);
    page.sent.forEach((url) => assert.match(url, accepted));
  }
});

test('an unknown source is direct, and other links and the right button are not counted', () => {
  const page = openPage('?from=somebody%40example.com');
  page.click('https://fenmark.app/compare/');
  page.click(null);
  page.click(downloadLinks[0], 'auxclick', 2);
  assert.deepEqual(page.sent, []);
  page.click(downloadLinks[0], 'auxclick', 1);
  assert.equal(page.sent.length, 1);
  assert.match(page.sent[0], /\/direct$/);
});

test('the click log holds only the time, the button and the source', () => {
  assert.match(nginx, /log_format click_count '\$time_iso8601 \$click_target \$click_source';/);
});
