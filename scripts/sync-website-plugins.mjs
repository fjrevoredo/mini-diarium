/**
 * Copies the plugins of one commit of the plugin repository into `website/plugins-src/`.
 *
 * Usage: bun run website:sync-plugins [full commit ID]
 *
 * Without a commit ID, it uses the newest commit of the default branch. Read the diff before you
 * commit it: it is what the website offers for download. Then run `bun run website:build-static`.
 */
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { getGitExecutable } from './check-test-runners.mjs';
import { isDirectRun } from './website-generator-utils.mjs';
import {
  COMMIT_ID,
  LOCK_FILE,
  PLUGINS_SRC_DIR,
  PLUGIN_ID,
  PLUGIN_REPOSITORY,
  pluginFiles,
  readPluginCatalog,
  sha256,
} from './website-plugin-catalog.mjs';

/** Writes the snapshot of `commit` (default: the newest commit) and returns the commit ID. */
export function syncPlugins({ repository, targetDir, commit }) {
  const cloneDir = mkdtempSync(path.join(tmpdir(), 'fenmark-plugins-'));
  const gitPath = getGitExecutable();
  const git = (...args) => execFileSync(gitPath, ['-C', cloneDir, ...args], { maxBuffer: 2 ** 26 });
  const gitText = (...args) => git(...args).toString('utf8').trim();

  try {
    execFileSync(gitPath, ['clone', '--quiet', '--no-checkout', repository, cloneDir]);
    const pinned = commit ?? gitText('rev-parse', 'HEAD');
    if (!COMMIT_ID.test(pinned)) throw new Error('Give a full commit ID (40 characters)');
    // Only the states of the default branch are reviewed. GitHub also serves commits of forks by ID,
    // and a merge brings in the unfinished commits of its pull request.
    if (!gitText('rev-list', '--first-parent', 'HEAD').split('\n').includes(pinned)) {
      throw new Error(`${pinned} is not a state of the default branch of ${repository}`);
    }

    const ids = gitText('ls-tree', '-d', '--name-only', `${pinned}:plugins`).split('\n').filter(Boolean);
    const plugins = {};
    const contents = [];
    for (const id of ids) {
      if (!PLUGIN_ID.test(id)) throw new Error(`"${id}" is not a valid plugin ID`);
      const files = {};
      for (const name of pluginFiles(id)) {
        const entry = gitText('ls-tree', pinned, `plugins/${id}/${name}`);
        // A symbolic link (mode 120000) would give a path as the content.
        if (!entry.startsWith('100644 blob ')) throw new Error(`${id}/${name} is not a normal file`);
        const bytes = git('show', `${pinned}:plugins/${id}/${name}`);
        if (bytes.includes('\r')) throw new Error(`${id}/${name} must have LF line endings`);
        files[name] = sha256(bytes);
        contents.push([path.join(targetDir, id, name), bytes]);
      }
      const updated = gitText('log', '-1', '--format=%cs', pinned, '--', `plugins/${id}`);
      plugins[id] = { updated, files };
    }

    rmSync(targetDir, { recursive: true, force: true });
    mkdirSync(targetDir, { recursive: true });
    for (const [filePath, bytes] of contents) {
      mkdirSync(path.dirname(filePath), { recursive: true });
      writeFileSync(filePath, bytes);
    }
    const lock = { commit: pinned, plugins };
    writeFileSync(path.join(targetDir, LOCK_FILE), `${JSON.stringify(lock, null, 2)}\n`);
    return pinned;
  } finally {
    rmSync(cloneDir, { recursive: true, force: true, maxRetries: 5 });
  }
}

if (isDirectRun(import.meta.url)) {
  const commit = syncPlugins({
    repository: `${PLUGIN_REPOSITORY}.git`,
    targetDir: PLUGINS_SRC_DIR,
    commit: process.argv[2],
  });
  const { plugins } = readPluginCatalog();
  console.log(`Copied ${plugins.length} plugin(s) from commit ${commit}`);
}
