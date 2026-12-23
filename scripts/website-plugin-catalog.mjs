// Reads the snapshot of the plugin repository in `website/plugins-src/`.
//
// The snapshot is in this repository because the website build must work without a network
// connection and give the same bytes every time. `scripts/sync-website-plugins.mjs` writes it.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const PLUGINS_SRC_DIR = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../website/plugins-src',
);
export const PLUGIN_REPOSITORY = 'https://github.com/fjrevoredo/fenmark-plugins';
export const LOCK_FILE = 'source.json';

export const PLUGIN_ID = /^[a-z0-9-]{1,64}$/;
export const COMMIT_ID = /^[0-9a-f]{40}$/;
const DATE = /^\d{4}-\d{2}-\d{2}$/;
const REQUIRED_KEYS = [
  'id',
  'name',
  'type',
  'extensions',
  'version',
  'author',
  'description',
  'homepage',
  'min_app_version',
];

/** The files of a plugin that the website needs. */
export const pluginFiles = (id) => [`${id}.rhai`, 'README.md'];

/** The object ID that Git gives to these bytes, so that a file can be compared with the commit. */
export function gitBlobId(bytes) {
  return createHash('sha1').update(`blob ${bytes.length}\0`).update(bytes).digest('hex');
}

/** Reads the header with the rules of `parse_header` in `mini-diarium-core`. */
export function parsePluginHeader(source, id) {
  // `trim` removes a byte order mark, but the app does not, and then it finds no header.
  if (source.startsWith('\ufeff')) throw new Error(`${id}: the script starts with a byte order mark`);
  const header = {};
  for (const line of source.split('\n').map((text) => text.trim())) {
    if (!line) continue;
    if (!line.startsWith('//')) break;
    const match = /^@([^:]+):(.*)$/.exec(line.replace(/^\/+/, '').trim());
    if (match) header[match[1]] = match[2].trim();
  }

  for (const key of REQUIRED_KEYS) {
    if (!header[key]) throw new Error(`${id}: @${key} is missing`);
    // Characters that a reader cannot see, for example those that change the reading direction.
    if (/[\p{Cc}\p{Cf}]/u.test(header[key])) throw new Error(`${id}: @${key} has a hidden character`);
  }
  header.type = header.type.toLowerCase();
  if (!PLUGIN_ID.test(id) || header.id !== id) {
    throw new Error(`${id}: the folder name and @id are different, or not valid`);
  }
  if (header.type !== 'import' && header.type !== 'export') {
    throw new Error(`${id}: @type must be import or export`);
  }

  const extensions = header.extensions
    .split(',')
    .map((extension) => extension.trim().replace(/^\.+/, ''))
    .filter(Boolean);
  if (extensions.length === 0) throw new Error(`${id}: @extensions names no file type`);

  return {
    id,
    name: header.name,
    type: header.type,
    extensions,
    version: header.version,
    author: header.author,
    description: header.description,
    minAppVersion: header.min_app_version,
  };
}

/** Reads one file and stops the build if it is not the file of the pinned commit. */
function readPinnedFile(pluginDir, fileName, expectedBlobId) {
  // A Windows checkout can have CRLF line endings; the commit has LF.
  const text = readFileSync(path.join(pluginDir, fileName), 'utf8').replaceAll('\r\n', '\n');
  if (gitBlobId(Buffer.from(text, 'utf8')) !== expectedBlobId) {
    throw new Error(
      `${path.join(pluginDir, fileName)} is not the file of the pinned commit. Change plugins in ${PLUGIN_REPOSITORY}, then run "bun run website:sync-plugins".`,
    );
  }
  return text;
}

/** Returns the pinned commit and its plugins, sorted by name. */
export function readPluginCatalog(sourceDir = PLUGINS_SRC_DIR) {
  const lock = JSON.parse(readFileSync(path.join(sourceDir, LOCK_FILE), 'utf8'));
  if (!COMMIT_ID.test(lock.commit)) throw new Error(`${LOCK_FILE}: commit must be a full commit ID`);

  const folders = readdirSync(sourceDir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name);
  const ids = Object.keys(lock.plugins);
  if (folders.sort().join() !== ids.sort().join()) {
    throw new Error(`${LOCK_FILE} and the folders in ${sourceDir} name different plugins`);
  }

  const plugins = ids.map((id) => {
    const { updated, files } = lock.plugins[id];
    if (!DATE.test(updated)) throw new Error(`${LOCK_FILE}: ${id} has no valid date`);
    const [script, readme] = pluginFiles(id).map((name) =>
      readPinnedFile(path.join(sourceDir, id), name, files[name]),
    );
    return { ...parsePluginHeader(script, id), updated, script, readme };
  });
  plugins.sort((a, b) => a.name.localeCompare(b.name, 'en'));
  return { commit: lock.commit, plugins };
}
