// Writes the plugin catalog: `website/plugins/`. See "Plugin Catalog" in website/AGENTS.md.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';
import { escapeHtml, formatDate, isDirectRun, slugify } from './website-generator-utils.mjs';
import { SITE_URL, buildHead, buildShell } from './website-page-shell.mjs';
import { PLUGIN_REPOSITORY, readPluginCatalog } from './website-plugin-catalog.mjs';

const OUTPUT_DIR = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../website/plugins',
);
// Change this date when the text of the index page changes. A new plugin version has its own date.
const INDEX_UPDATED = '2026-12-28';
const INDEX_TITLE = 'Fenmark Plugins: More Import and Export Formats';
const INDEX_DESCRIPTION =
  'Add file formats that Fenmark cannot import or export by itself. Each plugin is one open-source script that you can read before you install it.';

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
  `<a class="btn btn-secondary" href="${sourceUrl(commit, plugin.id)}" target="_blank" rel="noopener noreferrer" aria-label="Read the script of ${escapeHtml(plugin.name)} on GitHub">Read the script</a>`;

function factList(plugin) {
  const facts = [
    ['Type', TYPE_LABELS[plugin.type]],
    ['File types', fileTypes(plugin)],
    ['Version', plugin.version],
    ['Updated', formatDate(plugin.updated)],
    ['Author', plugin.author],
    ['Requires', `Fenmark ${plugin.minAppVersion} or later`],
  ];
  return `<dl class="plugin-facts">
${facts.map(([label, value]) => `  <div><dt>${label}</dt><dd>${escapeHtml(value)}</dd></div>`).join('\n')}
</dl>`;
}

const INSTALL_STEPS = `<ol>
  <li>Download the <code>.rhai</code> file. You do not need to open it.</li>
  <li>In Fenmark, go to <strong>Preferences → Plugins</strong> and click <strong>Install from file…</strong></li>
  <li>Select the file, check the details, and click <strong>Install</strong>.</li>
</ol>`;

/** A tile with the first file type. The badge and the details name all of them. */
function fileTile(plugin) {
  const [extension] = plugin.extensions;
  const long = extension.length > 4 ? ' plugin-tile-long' : '';
  return `<span class="plugin-tile plugin-tile-${plugin.type}${long}" aria-hidden="true"><span>.${escapeHtml(extension)}</span></span>`;
}

const typeBadge = (plugin) =>
  `<span class="plugin-badge plugin-badge-${plugin.type}">${TYPE_LABELS[plugin.type]}</span>`;

// A card has no download link: the visitor sees the export warning on the plugin page first.
// `js/main.js` reads the data attributes for the search, the filters and the sort order.
function renderCard(plugin) {
  const formats = plugin.extensions.map((extension) => extension.toLowerCase());
  const searchText = [plugin.name, plugin.author, plugin.description, plugin.type, fileTypes(plugin)];
  return `<li class="plugin-card" data-type="${plugin.type}" data-formats="${escapeHtml(formats.join(' '))}" data-updated="${plugin.updated}" data-search="${escapeHtml(searchText.join(' '))}">
  <div class="plugin-card-head">
    ${fileTile(plugin)}
    <div>
      <h2><a href="/plugins/${plugin.id}/">${escapeHtml(plugin.name)}</a></h2>
      <p class="plugin-author">by ${escapeHtml(plugin.author)}</p>
    </div>
  </div>
  <p class="plugin-description">${escapeHtml(plugin.description)}</p>
  <p class="plugin-card-types">${typeBadge(plugin)} <span>${escapeHtml(fileTypes(plugin))}</span></p>
  <p class="plugin-card-meta"><span>Version ${escapeHtml(plugin.version)}</span> <span>Updated <time datetime="${plugin.updated}">${formatDate(plugin.updated)}</time></span></p>
</li>`;
}

// Hidden until `js/main.js` shows it. `autocomplete="off"`: the address holds the filters, so the
// browser must not restore other values when the visitor comes back.
function renderFilters(plugins) {
  const typeOption = (value, label, count) =>
    `<label><input type="radio" name="type" value="${value}"${value ? '' : ' checked'} /><span>${label} <span class="plugin-count">${count}</span></span></label>`;
  const formats = [
    ...new Set(plugins.flatMap(({ extensions }) => extensions.map((name) => name.toLowerCase()))),
  ].sort((a, b) => a.localeCompare(b, 'en'));

  return `<form class="plugin-filters" id="plugin-filters" role="search" aria-label="Plugins" autocomplete="off" hidden>
      <div class="plugin-search">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-4-4" /></svg>
        <input type="search" name="q" aria-label="Search plugins" placeholder="Search by name, author, or file type" />
      </div>
      <fieldset class="plugin-types">
        <legend>Plugin type</legend>
        ${typeOption('', 'All', plugins.length)}
${Object.entries(TYPE_LABELS)
  .map(([type, label]) => `        ${typeOption(type, label, plugins.filter((plugin) => plugin.type === type).length)}`)
  .join('\n')}
      </fieldset>
      <label class="plugin-select">File type
        <select name="format">
          <option value="">Any</option>
${formats.map((format) => `          <option value="${escapeHtml(format)}">.${escapeHtml(format)}</option>`).join('\n')}
        </select>
      </label>
      <label class="plugin-select">Sort by
        <select name="sort">
          <option value="">Name</option>
          <option value="updated">Recently updated</option>
        </select>
      </label>
    </form>`;
}

function renderIndexPage({ plugins }) {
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
<section class="blog-hero plugin-hero">
  <div class="container">
    <h1>Plugins for Fenmark</h1>
    <p class="plugin-lead">
      Import or export a file format that Fenmark does not support by itself. Each plugin is one free, open-source script, and the Fenmark maintainer <a href="#review">reads it</a> before it is listed here.
    </p>
  </div>
</section>

<section class="plugin-section">
  <div class="container">
    ${renderFilters(plugins)}
    <div class="plugin-status">
      <p id="plugin-status" role="status">${plugins.length} ${plugins.length === 1 ? 'plugin' : 'plugins'}</p>
      <button type="button" id="plugin-clear" hidden>Clear search and filters</button>
    </div>
    <ul class="plugin-grid" id="plugin-grid">
${plugins.map(renderCard).join('\n')}
      <li class="plugin-share" id="plugin-share">
        <h2><a href="${PLUGIN_REPOSITORY}/blob/main/CONTRIBUTING.md" target="_blank" rel="noopener noreferrer">Missing a format?</a></h2>
        <p>Write a plugin for it and open a pull request on GitHub. The contribution guide shows how.</p>
      </li>
    </ul>
    <p class="plugin-empty" id="plugin-empty" hidden>No plugins match.</p>

    <div class="prose plugin-notes">
      <section>
      <h2 id="install">Install a plugin</h2>
      ${INSTALL_STEPS}
      <p>Fenmark never goes online, so it cannot tell you about updates. Compare the version in <strong>Preferences → Plugins</strong> with the version here, and install the new file over the old one. The <a href="/docs/plugins/">documentation</a> covers the rest, including how to write a plugin.</p>
      </section>

      <section>
      <h2 id="review">What the review covers</h2>
      <p>The maintainer reads the script of every version before it is listed. A review can miss something, so it is not a guarantee.</p>
      <p>No plugin can open your files or use the network. An export plugin does see every entry that you export with it, and it decides what goes into the file. Read its script before you use it: each plugin page links to it, and all of them are in the <a href="${PLUGIN_REPOSITORY}" target="_blank" rel="noopener noreferrer">plugin repository</a>.</p>
      </section>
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
<section class="blog-post-hero plugin-hero">
  <div class="container">
    <nav class="breadcrumbs" aria-label="Breadcrumb">
      <a href="/">Home</a>
      <span>/</span>
      <a href="/plugins/">Plugins</a>
      <span>/</span>
      <span>${name}</span>
    </nav>
    <div class="post-header">
      <div class="plugin-title">
        ${fileTile(plugin)}
        <div>
          <h1>${name}</h1>
          <p class="plugin-author">by ${escapeHtml(plugin.author)}</p>
        </div>
      </div>
      <p class="plugin-card-types">${typeBadge(plugin)} <span>${escapeHtml(fileTypes(plugin))}</span></p>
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
          <p><a href="/plugins/#review">What the review covers</a></p>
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
