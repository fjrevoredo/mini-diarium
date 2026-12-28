import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { JSDOM } from 'jsdom';

import { EXPORT_WARNING, catalogPages, renderReadme, writeCatalog } from './generate-website-plugins.mjs';
import { syncPlugins } from './sync-website-plugins.mjs';
import { parsePluginHeader, readPluginCatalog } from './website-plugin-catalog.mjs';

const COMMIT = 'a'.repeat(40);

function tempDir(t) {
  const dir = mkdtempSync(path.join(tmpdir(), 'plugin-catalog-test-'));
  t.after(() => rmSync(dir, { recursive: true, force: true, maxRetries: 5 }));
  return dir;
}

const script = (changes = {}) => {
  const header = {
    id: 'demo',
    name: 'Demo',
    type: 'export',
    extensions: 'txt, .md',
    version: '1.0.0',
    author: 'Ada',
    description: 'Writes: a file.',
    homepage: 'https://example.com/',
    min_app_version: '0.11.0',
    ...changes,
  };
  const lines = Object.entries(header).map(([key, value]) => `// @${key}: ${value}`);
  return `${lines.join('\n')}\n\nfn format_entries(e) { "" }\n// @id: not-the-header\n`;
};

/** A plugin repository with one commit, and the ID of that commit. */
function makeRepository(t, files) {
  const repository = tempDir(t);
  const git = (...args) =>
    execFileSync('git', ['-C', repository, '-c', 'user.name=T', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false', '-c', 'core.autocrlf=false', ...args]).toString().trim();
  git('init', '--quiet', '-b', 'main');
  const commit = (changes) => {
    for (const [name, content] of Object.entries(changes)) {
      mkdirSync(path.dirname(path.join(repository, name)), { recursive: true });
      writeFileSync(path.join(repository, name), content);
    }
    git('add', '-A');
    git('commit', '--quiet', '-m', 'x');
    return git('rev-parse', 'HEAD');
  };
  return { repository, git, commit, first: commit(files) };
}

const demoFiles = {
  'plugins/demo/demo.rhai': script(),
  'plugins/demo/README.md': '# Demo\n\nText.\n',
  'plugins/demo/samples/a/input.json': '{}',
};

test('parsePluginHeader reads the header only', () => {
  assert.deepEqual(parsePluginHeader(script(), 'demo'), {
    id: 'demo',
    name: 'Demo',
    type: 'export',
    extensions: ['txt', 'md'],
    version: '1.0.0',
    author: 'Ada',
    description: 'Writes: a file.',
    minAppVersion: '0.11.0',
  });
});

test('parsePluginHeader refuses headers that the catalog cannot show', () => {
  for (const [changes, message] of [
    [{ author: '' }, /@author is missing/],
    [{ id: 'other' }, /folder name/],
    [{ type: 'insert' }, /@type/],
    [{ name: 'a\u202eb' }, /hidden character/],
    [{ extensions: ', .' }, /no file type/],
  ]) {
    assert.throws(() => parsePluginHeader(script(changes), 'demo'), message);
  }
  assert.throws(() => parsePluginHeader(`\ufeff${script()}`, 'demo'), /byte order mark/);
});

test('syncPlugins copies a commit of the default branch, and the build refuses a changed file', (t) => {
  const { repository, git, commit, first } = makeRepository(t, demoFiles);
  commit({ 'plugins/demo/demo.rhai': script({ version: '2.0.0' }) });
  const targetDir = path.join(tempDir(t), 'src');
  const version = () => readPluginCatalog(targetDir).plugins[0].version;

  syncPlugins({ repository, targetDir });
  assert.equal(version(), '2.0.0');
  assert.equal(syncPlugins({ repository, targetDir, commit: first }), first);
  assert.equal(version(), '1.0.0');

  const readme = path.join(targetDir, 'demo/README.md');
  writeFileSync(readme, '# Demo\r\n\r\nText.\r\n');
  assert.equal(version(), '1.0.0');
  writeFileSync(readme, 'Changed');
  assert.throws(version, /not the file of the pinned commit/);
  mkdirSync(path.join(targetDir, 'extra'));
  assert.throws(version, /name different plugins/);

  // GitHub also serves commits that are not in the default branch.
  git('checkout', '--quiet', '-b', 'fork');
  const unreviewed = commit({ 'plugins/demo/demo.rhai': script({ version: '6.6.6' }) });
  git('checkout', '--quiet', 'main');
  assert.throws(
    () => syncPlugins({ repository, targetDir, commit: unreviewed }),
    /not a state of the default branch/,
  );
  // The commits of a merged pull request can be older than its review.
  git('merge', '--quiet', '--no-ff', '-m', 'merge', 'fork');
  assert.throws(
    () => syncPlugins({ repository, targetDir, commit: unreviewed }),
    /not a state of the default branch/,
  );
  syncPlugins({ repository, targetDir });
  assert.equal(version(), '6.6.6');
  assert.throws(() => syncPlugins({ repository, targetDir, commit: 'main' }), /full commit ID/);
});

test('syncPlugins refuses a symbolic link and a bad folder name', (t) => {
  const { repository, git, commit } = makeRepository(t, demoFiles);
  const targetDir = path.join(tempDir(t), 'src');
  const blob = git('rev-parse', 'HEAD:plugins/demo/README.md');
  git('update-index', '--cacheinfo', `120000,${blob},plugins/demo/README.md`);
  git('commit', '--quiet', '-m', 'link');
  assert.throws(() => syncPlugins({ repository, targetDir }), /not a normal file/);

  git('reset', '--quiet', '--hard', 'HEAD~1');
  commit({ 'plugins/Bad Name/README.md': 'x' });
  assert.throws(() => syncPlugins({ repository, targetDir }), /not a valid plugin ID/);
});

test('renderReadme does not trust the README', () => {
  const html = renderReadme(
    [
      '# Demo',
      '# Second title',
      '## What <b>x</b>',
      '<script>alert(1)</script>',
      'Inline <img src=x onerror=alert(1)>',
      '[bad](javascript:alert(1)) [plain](http://example.com/)',
      '[samples](samples/a) [top](#second-title) [site](https://example.com/?a="b)',
      '![shot](https://tracker.example/p.png)',
      '```\n<i>code</i>\n```',
    ].join('\n\n'),
    { id: 'demo', commit: COMMIT },
  );

  assert.doesNotMatch(html, /<(h1|script|img|b|i)\b|javascript:|http:/);
  assert.match(html, /<h2 id="readme-second-title">/);
  assert.match(html, /href="#readme-second-title">top/);
  assert.match(html, new RegExp(`fenmark-plugins/blob/${COMMIT}/plugins/demo/samples/a" target="_blank"`));
  assert.match(html, /<a href="https:\/\/tracker\.example\/p\.png"[^>]*>shot<\/a>/);
  assert.match(html, /&lt;i&gt;code/);
});

test('renderReadme gives valid headings and links', () => {
  const render = (readme) => renderReadme(readme, { id: 'demo', commit: COMMIT });
  assert.match(
    render('## Same\n\n## Same\n\n## 日本語\n\n## See [docs](https://example.com/)'),
    /id="readme-same">[^]*id="readme-same-1">[^]*<h2>日本語<[^]*id="readme-see-docs">/,
  );
  const badge = render('[![CI](https://example.com/a.png)](https://example.com/)');
  assert.equal(badge.match(/<a /g).length, 1);
  assert.match(badge, />CI<\/a>/);
});

test('renderReadme shows or refuses text that a reader cannot see', () => {
  const render = (readme) => renderReadme(readme, { id: 'demo', commit: COMMIT });
  for (const readme of ['a\u202eb', 'a&#x202e;b', 'a&#8203;b', '`a\u2066b`']) {
    assert.throws(() => render(readme), /hidden character/, readme);
  }
  assert.match(render('a&rlm;b &amp; c'), /a&amp;rlm;b &amp; c/);
  assert.match(render('👩‍💻'), /👩‍💻/u);
});

test('writeCatalog escapes the header, copies the script, and removes old plugins', (t) => {
  const outputDir = path.join(tempDir(t), 'plugins');
  const evil = '</script><img src=x>';
  const plugin = (id, changes) => {
    const source = script({ id, ...changes });
    return { ...parsePluginHeader(source, id), updated: '2027-01-02', script: source, readme: 'Hi' };
  };
  const read = (name) => readFileSync(path.join(outputDir, name), 'utf8');

  writeCatalog({ commit: COMMIT, plugins: [plugin('old')] }, outputDir);
  const catalog = {
    commit: COMMIT,
    plugins: [plugin('demo', { name: evil, author: evil }), plugin('reader', { type: 'import' })],
  };
  writeCatalog(catalog, outputDir);

  assert.throws(() => read('old/index.html'), /ENOENT/);
  assert.equal(read('demo/demo.rhai'), catalog.plugins[0].script);
  for (const page of ['index.html', 'demo/index.html']) {
    assert.ok(!read(page).includes(evil), page);
  }
  assert.ok(read('demo/index.html').includes(EXPORT_WARNING));
  assert.ok(read('demo/index.html').includes(`/blob/${COMMIT}/plugins/demo/demo.rhai`));
  // The list has no warning, so a download must start on the plugin page.
  assert.doesNotMatch(read('index.html'), /href="[^"]*\.rhai"/);
  assert.ok(!read('reader/index.html').includes(EXPORT_WARNING));
  assert.deepEqual(
    catalogPages(catalog).map((page) => [page.url, page.updated]),
    [
      ['https://fenmark.app/plugins/', '2027-01-02'],
      ['https://fenmark.app/plugins/demo/', '2027-01-02'],
      ['https://fenmark.app/plugins/reader/', '2027-01-02'],
    ],
  );
});

test('the catalog page searches, filters and sorts, and keeps the choices in the address', (t) => {
  const outputDir = path.join(tempDir(t), 'plugins');
  const plugin = (id, updated, changes) => ({
    ...parsePluginHeader(script({ id, ...changes }), id),
    updated,
    script: '',
    readme: '',
  });
  const plugins = [
    plugin('alpha', '2027-01-01', { name: 'Alpha', extensions: 'TXT, md', author: 'Zoé' }),
    plugin('beta', '2027-03-01', { name: 'Beta', type: 'import', extensions: 'json' }),
    plugin('gamma', '2027-02-01', { name: 'Gamma', type: 'import', extensions: 'txt' }),
  ];
  writeCatalog({ commit: COMMIT, plugins }, outputDir);
  const html = readFileSync(path.join(outputDir, 'index.html'), 'utf8');
  const siteScript = readFileSync(new URL('../website/js/main.js', import.meta.url), 'utf8');

  const open = (search) => {
    const { window } = new JSDOM(html, {
      url: `https://fenmark.app/plugins/${search}`,
      runScripts: 'outside-only',
    });
    window.matchMedia = () => ({ matches: false });
    window.eval(siteScript);
    const { document } = window;
    const form = document.getElementById('plugin-filters');
    return {
      form,
      document,
      search: () => window.location.search,
      names: () =>
        [...document.querySelectorAll('.plugin-card:not([hidden]) h2')].map((h2) => h2.textContent),
      set(name, value) {
        form.elements[name].value = value;
        form.dispatchEvent(new window.Event('input'));
      },
    };
  };

  const page = open('?from=yt');
  assert.equal(page.form.hidden, false);
  assert.deepEqual(page.names(), ['Alpha', 'Beta', 'Gamma']);
  page.set('sort', 'updated');
  assert.deepEqual(page.names(), ['Beta', 'Gamma', 'Alpha']);
  page.set('format', 'txt');
  assert.deepEqual(page.names(), ['Gamma', 'Alpha']);
  page.set('type', 'export');
  assert.deepEqual(page.names(), ['Alpha']);
  page.set('q', ' zoe  .md ');
  assert.deepEqual(page.names(), ['Alpha']);
  assert.equal(page.document.getElementById('plugin-status').textContent, '1 of 3 plugins');
  assert.equal(page.search(), '?from=yt&sort=updated&format=txt&type=export&q=zoe++.md');
  assert.deepEqual(open(page.search()).names(), ['Alpha']);

  page.set('q', 'nothing');
  assert.deepEqual(page.names(), []);
  assert.equal(page.document.getElementById('plugin-empty').hidden, false);
  page.document.getElementById('plugin-clear').click();
  assert.deepEqual(page.names(), ['Beta', 'Gamma', 'Alpha']);
  assert.equal(page.search(), '?from=yt&sort=updated');

  assert.deepEqual(open('?type=x&format=x&sort=x').names(), ['Alpha', 'Beta', 'Gamma']);
});

test('the export warning is the warning of the app', () => {
  const locale = readFileSync(new URL('../src/i18n/locales/en.ts', import.meta.url), 'utf8');
  assert.ok(locale.includes(`'${EXPORT_WARNING}'`));
});
