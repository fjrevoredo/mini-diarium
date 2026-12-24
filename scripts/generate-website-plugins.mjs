// Writes the plugin catalog: `website/plugins/`. See "Plugin Catalog" in website/CLAUDE.md.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';
import { escapeHtml, isDirectRun, slugify } from './website-generator-utils.mjs';
import { SITE_URL, buildHead, buildShell } from './website-page-shell.mjs';
import { PLUGIN_REPOSITORY, readPluginCatalog } from './website-plugin-catalog.mjs';

const OUTPUT_DIR = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../website/plugins',
);
// Change this date when the text of the index page changes. A new plugin version has its own date.
const INDEX_UPDATED = '2026-12-23';
const INDEX_TITLE = 'Fenmark Plugins: More Import and Export Formats';
const INDEX_DESCRIPTION =
  'Free, open-source plugins that add import and export formats to Fenmark. Read the source, download one file, and install it. The app never goes online.';

const TYPE_LABELS = { import: 'Import', export: 'Export' };
// The text of `plugins.exportWarning` in src/i18n/locales/en.ts. A test compares them.
export const EXPORT_WARNING =
  'This plugin can read every entry that you export with it. It decides what goes into the export file.';

const pageUrl = (id) => `${SITE_URL}/plugins/${id}/`;
const downloadPath = (id) => `/plugins/${id}/${id}.rhai`;
const sourceUrl = (commit, id) =>
  `${PLUGIN_REPOSITORY}/blob/${commit}/plugins/${id}/${id}.rhai`;
const fileTypes = (plugin) => plugin.extensions.map((extension) => `.${extension}`).join(', ');

// Control characters, and characters that change the reading direction or are not visible. The
// joiners U+200C and U+200D are not here: emoji and some languages need them.
const HIDDEN_CHARACTER =
  /[\0-\x08\x0b-\x1f\x7f-\x9f\u00ad\u061c\u200b\u200e\u200f\u202a-\u202e\u2060-\u206f\ufeff\u{e0000}-\u{e007f}]/u;
// Any other entity, for example `&rlm;`, shows as text.
const OTHER_ENTITY = /&(?!(?:amp|lt|gt|quot|#39|nbsp);)/g;

/**
 * Renders the README of a plugin. Other people write it, so raw HTML shows as text, links can only
 * open `https://` pages, and an image becomes a link: the page itself loads nothing from other sites.
 */
export function renderReadme(readme, { id, commit }) {
  const resolveHref = (href) => {
    if (href.startsWith('#')) return `#readme-${slugify(href)}`;
    const base = `${PLUGIN_REPOSITORY}/blob/${commit}/plugins/${id}/`;
    if (!URL.canParse(href, base)) return null;
    const target = new URL(href, base);
    return target.protocol === 'https:' ? target.href : null;
  };
  const link = (href, html) => {
    const target = resolveHref(href);
    if (!target) return html;
    const external = target.startsWith('#') ? '' : ' target="_blank" rel="noopener noreferrer"';
    return `<a href="${escapeHtml(target)}"${external}>${html}</a>`;
  };

  const usedIds = new Map();
  let inLink = false;

  const marked = new Marked({
    gfm: true,
    renderer: {
      // The page has its own h1, the plugin name.
      heading(token) {
        const level = Math.max(token.depth, 2);
        const html = this.parser.parseInline(token.tokens);
        const slug = slugify(this.parser.parseInline(token.tokens, this.parser.textRenderer));
        const count = usedIds.get(slug) ?? 0;
        usedIds.set(slug, count + 1);
        const id = slug ? ` id="readme-${slug}${count ? `-${count}` : ''}"` : '';
        return `<h${level}${id}>${html}</h${level}>\n`;
      },
      link(token) {
        inLink = true;
        const html = this.parser.parseInline(token.tokens);
        inLink = false;
        return link(token.href, html);
      },
      image(token) {
        const text = escapeHtml(token.text || 'Image');
        return inLink ? text : link(token.href, text);
      },
      html(token) {
        return escapeHtml(token.text);
      },
    },
  });

  const html = marked.parse(readme.replace(/^\s*# .*\n/, '')).replace(OTHER_ENTITY, '&amp;');
  if (HIDDEN_CHARACTER.test(html)) throw new Error(`${id}: README.md has a hidden character`);
  return html;
}

const structuredData = (graph) => ({ '@context': 'https://schema.org', '@graph': graph });

const breadcrumbs = (...names) => ({
  '@type': 'BreadcrumbList',
  itemListElement: names.map(([name, item], index) => ({
    '@type': 'ListItem',
    position: index + 1,
    name,
    item,
  })),
});

const publisher = { '@type': 'Organization', name: 'Fenmark', url: SITE_URL };

const exportWarning = (plugin) =>
  plugin.type === 'export'
    ? `<p class="plugin-warning"><strong>Export plugin.</strong> ${EXPORT_WARNING}</p>`
    : '';

const downloadButton = (plugin) =>
  `<a class="btn btn-primary" href="${downloadPath(plugin.id)}" download aria-label="Download ${escapeHtml(plugin.name)}">Download</a>`;

const sourceButton = (plugin, commit) =>
  `<a class="btn btn-secondary" href="${sourceUrl(commit, plugin.id)}" target="_blank" rel="noopener noreferrer" aria-label="Source of ${escapeHtml(plugin.name)} on GitHub">Source</a>`;

function factList(plugin) {
  const facts = [
    ['Type', TYPE_LABELS[plugin.type]],
    ['File types', fileTypes(plugin)],
    ['Version', plugin.version],
    ['Author', plugin.author],
    ['Needs', `Fenmark ${plugin.minAppVersion} or later`],
  ];
  return `<dl class="plugin-facts">
${facts.map(([label, value]) => `  <div><dt>${label}</dt><dd>${escapeHtml(value)}</dd></div>`).join('\n')}
</dl>`;
}

const INSTALL_STEPS = `<ol>
  <li>Download the <code>.rhai</code> file. Do not open it: it is a script for Fenmark.</li>
  <li>In Fenmark, open <strong>Preferences → Plugins</strong> and click <strong>Install from file…</strong></li>
  <li>Select the file, check the details, and click <strong>Install</strong>. No restart is necessary.</li>
</ol>`;

function renderCard(plugin, commit) {
  return `<article class="plugin-card">
  <h2><a href="/plugins/${plugin.id}/">${escapeHtml(plugin.name)}</a></h2>
  <p>${escapeHtml(plugin.description)}</p>
  ${factList(plugin)}
  ${exportWarning(plugin)}
  <div class="plugin-actions">
    ${downloadButton(plugin)}
    <a class="btn btn-secondary" href="/plugins/${plugin.id}/" aria-label="README of ${escapeHtml(plugin.name)}">README</a>
    ${sourceButton(plugin, commit)}
  </div>
</article>`;
}

function renderIndexPage({ commit, plugins }) {
  const url = `${SITE_URL}/plugins/`;
  const head = buildHead({
    pageTitle: INDEX_TITLE,
    description: INDEX_DESCRIPTION,
    canonical: url,
    ogType: 'website',
    structuredData: structuredData([
      {
        '@type': 'CollectionPage',
        '@id': `${url}#page`,
        url,
        name: INDEX_TITLE,
        description: INDEX_DESCRIPTION,
        inLanguage: 'en-US',
        dateModified: indexUpdated(plugins),
        publisher,
        hasPart: plugins.map((plugin) => ({ '@id': `${pageUrl(plugin.id)}#plugin` })),
      },
      breadcrumbs(['Home', SITE_URL], ['Plugins', url]),
    ]),
  });

  return buildShell({
    activePage: 'plugins',
    head,
    content: `
<section class="blog-hero">
  <div class="container">
    <p class="hero-eyebrow">Fenmark plugins</p>
    <h1>More import and export formats</h1>
    <p class="plugin-lead">
      A plugin is one small script file that adds a file format to Fenmark. All plugins here are free and open source.
    </p>
  </div>
</section>

<section class="plugin-section">
  <div class="container">
    <div class="plugin-list">
${plugins.map((plugin) => renderCard(plugin, commit)).join('\n')}
    </div>

    <div class="prose plugin-notes">
      <h2 id="install">Install a plugin</h2>
      ${INSTALL_STEPS}
      <p>To update a plugin, download the new version and install it the same way. Fenmark never goes online, so it cannot tell you that there is a new version: compare the version in <strong>Preferences → Plugins</strong> with this page. The <a href="/docs/plugins/">plugin documentation</a> has the details.</p>

      <h2 id="review">Reviewed, but not a guarantee</h2>
      <p>The maintainer of Fenmark reads the source code of every version before it is on this page. A review lowers the risk, but it cannot prove that a script is safe. Plugins have no access to your files or to the network. An export plugin reads the entries that you export with it, so read its script first.</p>

      <h2 id="submit">Share your own plugin</h2>
      <p>Send it to the <a href="${PLUGIN_REPOSITORY}" target="_blank" rel="noopener noreferrer">plugin repository</a> on GitHub. The <a href="${PLUGIN_REPOSITORY}/blob/main/CONTRIBUTING.md" target="_blank" rel="noopener noreferrer">contribution guide</a> lists what a plugin needs.</p>
    </div>
  </div>
</section>`,
  });
}

function renderPluginPage(plugin, commit) {
  const url = pageUrl(plugin.id);
  const name = escapeHtml(plugin.name);
  const head = buildHead({
    pageTitle: `${plugin.name} | Fenmark Plugins`,
    description: summary(plugin),
    author: plugin.author,
    canonical: url,
    ogType: 'website',
    structuredData: structuredData([
      {
        '@type': 'SoftwareSourceCode',
        '@id': `${url}#plugin`,
        url,
        name: plugin.name,
        description: plugin.description,
        version: plugin.version,
        author: { '@type': 'Person', name: plugin.author },
        programmingLanguage: 'Rhai',
        codeRepository: PLUGIN_REPOSITORY,
        dateModified: plugin.updated,
        publisher,
      },
      breadcrumbs(['Home', SITE_URL], ['Plugins', `${SITE_URL}/plugins/`], [plugin.name, url]),
    ]),
  });

  return buildShell({
    activePage: 'plugins',
    head,
    content: `
<section class="blog-post-hero">
  <div class="container">
    <nav class="breadcrumbs" aria-label="Breadcrumb">
      <a href="/">Home</a>
      <span>/</span>
      <a href="/plugins/">Plugins</a>
      <span>/</span>
      <span>${name}</span>
    </nav>
    <div class="post-header">
      <h1>${name}</h1>
      <p class="plugin-lead">${escapeHtml(plugin.description)}</p>
      ${exportWarning(plugin)}
      <div class="plugin-actions">
        ${downloadButton(plugin)}
        ${sourceButton(plugin, commit)}
      </div>
    </div>
  </div>
</section>

<section class="blog-post-body">
  <div class="container">
    <div class="blog-post-layout">
      <article class="blog-post prose" aria-label="README of ${name}">
${renderReadme(plugin.readme, { id: plugin.id, commit })}
      </article>
      <aside class="blog-sidebar">
        <div class="blog-sidebar-card">
          <h2>Details</h2>
          ${factList(plugin)}
        </div>
        <div class="blog-sidebar-card prose">
          <h2>Install</h2>
          ${INSTALL_STEPS}
          <p>All plugins are <a href="/plugins/#review">reviewed, but not guaranteed</a>.</p>
        </div>
      </aside>
    </div>
  </div>
</section>`,
  });
}

const summary = (plugin) =>
  `${plugin.name} is a free ${plugin.type} plugin for Fenmark, the encrypted offline journal. ${plugin.description}`;

const indexUpdated = (plugins) =>
  plugins.reduce((latest, { updated }) => (updated > latest ? updated : latest), INDEX_UPDATED);

/** The catalog pages for the sitemap and llms.txt, which `generate-website-blog.mjs` writes. */
export function catalogPages({ plugins } = readPluginCatalog()) {
  return [
    {
      title: 'Plugins',
      url: `${SITE_URL}/plugins/`,
      summary: INDEX_DESCRIPTION,
      updated: indexUpdated(plugins),
    },
    ...plugins.map((plugin) => ({
      title: `Plugin: ${plugin.name}`,
      url: pageUrl(plugin.id),
      summary: summary(plugin),
      updated: plugin.updated,
    })),
  ];
}

export function writeCatalog(catalog, outputDir) {
  rmSync(outputDir, { recursive: true, force: true });
  mkdirSync(outputDir, { recursive: true });
  writeFileSync(path.join(outputDir, 'index.html'), renderIndexPage(catalog));
  for (const plugin of catalog.plugins) {
    const pluginDir = path.join(outputDir, plugin.id);
    mkdirSync(pluginDir);
    writeFileSync(path.join(pluginDir, 'index.html'), renderPluginPage(plugin, catalog.commit));
    writeFileSync(path.join(pluginDir, `${plugin.id}.rhai`), plugin.script);
  }
}

if (isDirectRun(import.meta.url)) {
  const catalog = readPluginCatalog();
  writeCatalog(catalog, OUTPUT_DIR);
  console.log(`Generated plugin catalog with ${catalog.plugins.length} plugin(s)`);
}
