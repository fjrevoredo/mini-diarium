// Removes this workspace's binaries from cargo-llvm-cov's target directory before a coverage run.
//
// cargo-llvm-cov puts every executable and dynamic library with a workspace name into its report.
// Its own cleanup (`cargo clean --package`) deletes only the crate types that a package builds
// today, so a library of a removed crate type stays for ever. Its old line numbers then appear in
// lcov.info as uncovered lines of the current source. cargo-llvm-cov rebuilds the workspace crates
// on each run, so this removal adds no build time.
import { readdirSync, rmSync } from 'node:fs';
import path from 'node:path';

const OBJECT_RE = /^(?:lib)?mini[-_]diarium(?:[-_][a-z]+)*(?:-[0-9a-f]+)?(?:\.(?:exe|dll|so|dylib))?$/i;

export function coverageTargetDir(root, env = process.env) {
  if (env.CARGO_LLVM_COV_TARGET_DIR) return path.resolve(root, env.CARGO_LLVM_COV_TARGET_DIR);
  return path.join(path.resolve(root, env.CARGO_TARGET_DIR || 'target'), 'llvm-cov-target');
}

/** Deletes the workspace binaries and returns their paths. Dependencies are kept. */
export function removeCoverageObjects(root, env = process.env) {
  const profileDir = path.join(coverageTargetDir(root, env), 'debug');
  const removed = [];
  for (const dir of [profileDir, path.join(profileDir, 'deps'), path.join(profileDir, 'examples')]) {
    let entries;
    try {
      entries = readdirSync(dir, { withFileTypes: true });
    } catch (error) {
      if (error.code === 'ENOENT') continue;
      throw error;
    }
    for (const entry of entries) {
      if (!entry.isFile() || !OBJECT_RE.test(entry.name)) continue;
      const file = path.join(dir, entry.name);
      rmSync(file);
      removed.push(file);
    }
  }
  return removed;
}
