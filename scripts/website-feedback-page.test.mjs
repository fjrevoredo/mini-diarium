import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

const url = (path) => new URL(`../website/${path}`, import.meta.url);
const read = (path) => readFileSync(url(path), 'utf8');
const FORM_LINK = /href="(https:\/\/cryptpad\.fr\/form\/[^"]*)"/g;

test('the feedback page links to the survey and to the permanent form', () => {
  assert.ok(existsSync(url('feedback/index.html')), 'website/feedback/index.html is missing');
  const links = [...read('feedback/index.html').matchAll(FORM_LINK)].map((match) => match[1]);

  assert.equal(new Set(links).size, 2);
  for (const link of links) {
    // An /edit/ link is the author link: it gives access to all answers.
    assert.match(link, /^https:\/\/cryptpad\.fr\/form\/#\/2\/form\/view\/[^/?]+\/$/);
  }
});

test('the feedback page offers email and links to the privacy page', () => {
  const page = read('feedback/index.html');
  assert.match(page, /href="mailto:minidiarium@gmail\.com"/);
  assert.match(page, /href="\/privacy\/#survey-and-feedback-form"/);
  assert.match(read('privacy/index.html'), /id="survey-and-feedback-form"/);
});

test('/survey redirects to the feedback page with a temporary redirect', () => {
  const block = read('nginx.conf').match(/location ~ \^\/survey\/\?\$ \{([^}]*)\}/);
  assert.ok(block, 'nginx.conf has no /survey location');
  assert.match(block[1], /return 302 \/feedback\/;/);
});
