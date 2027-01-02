/// <reference types="node" />
import { tmpdir } from 'node:os';
import {
  statSync,
  writeFileSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  symlinkSync,
  readdirSync,
  readFileSync,
  realpathSync,
} from 'node:fs';
import { join } from 'node:path';
import { describe, it, expect } from 'vitest';

// Regression guard for https://github.com/fjrevoredo/mini-diarium/issues/273
// (full RCA: docs/archive/2026-08-27-issue-273-enter-key-rca.md).
//
// A duplicate prosemirror-model install silently breaks TipTap's node-splitting and
// node-wrapping commands (Enter at the end of a paragraph, list/blockquote toggling):
// `Transaction.split`'s `NodeType.create`/`Fragment.from` throws a RangeError when it
// crosses the module boundary between two loaded copies, and the exception escapes before
// `preventDefault()` runs, so the keystroke silently does nothing instead of surfacing an
// error. package-lock.json/npm never produced the duplicate; it was a bun-hoisting gap
// introduced by the @tiptap/* ^3.30.1 bump (07bff56), fixed via the "prosemirror-model"
// entry in package.json's "overrides" block. A component-level test cannot catch this:
// Vitest resolves a single hoisted prosemirror-model from node_modules regardless of what
// bun's own tree looks like, so this walks the installed tree directly instead.
//
// A nested copy of prosemirror-view or dompurify is a security risk: it puts an old version with
// known faults into the app bundle, and Dependabot reads only package-lock.json, where the copy
// does not exist.
const SINGLE_COPY_PACKAGES = ['prosemirror-model', 'prosemirror-view', 'dompurify'];

function findPackageCopies(root: string, name: string): string[] {
  const found = new Set<string>();
  const visited = new Set<string>();

  // Only install directories can contain dependencies. Skip package source,
  // build output and assets, including those of linked workspaces.
  function visit(path: string, kind: 'modules' | 'scope' | 'store') {
    let dir: string;
    let entries;
    try {
      if (!statSync(path, { throwIfNoEntry: false })?.isDirectory()) return;
      dir = realpathSync(path);
      const key = `${kind}:${dir}`;
      if (visited.has(key)) return;
      visited.add(key);
      entries = readdirSync(dir, { withFileTypes: true });
    } catch {
      return; // A linked install may be inaccessible or disappear during traversal.
    }
    for (const entry of entries) {
      if (!entry.isDirectory() && !entry.isSymbolicLink()) continue;
      if (entry.name === '.bin') continue;
      const child = join(dir, entry.name);
      if (entry.isSymbolicLink()) {
        try {
          if (!statSync(child).isDirectory()) continue;
        } catch {
          continue; // Dangling or inaccessible link.
        }
      }
      if (entry.name === 'node_modules') visit(child, 'modules');
      else if (kind === 'modules' && entry.name.startsWith('@')) visit(child, 'scope');
      else if (kind === 'modules' && entry.name.startsWith('.')) visit(child, 'store');
      else {
        if (kind === 'modules' && entry.name === name) {
          found.add(realpathSync(child));
        }
        visit(join(child, 'node_modules'), 'modules');
      }
    }
  }

  visit(root, 'modules');
  return [...found];
}

describe('package install dedup guard', () => {
  it('finds distinct nested installs and follows linked packages without looping', () => {
    const dir = mkdtempSync(join(tmpdir(), 'pm-dedup-'));
    try {
      const root = join(dir, 'node_modules');
      expect(findPackageCopies(root, 'prosemirror-model')).toEqual([]);
      const paths = [
        join(root, 'prosemirror-model'),
        join(root, '@scope/pkg/node_modules/prosemirror-model'),
        join(root, '.pnpm/pkg@1/node_modules/prosemirror-model'),
        join(root, '.bun/pkg@2/node_modules/prosemirror-model'),
        join(dir, 'workspace/node_modules/prosemirror-model'),
      ];
      for (const path of paths) mkdirSync(path, { recursive: true });
      symlinkSync(join(dir, 'workspace'), join(root, 'linked'), 'junction');
      symlinkSync(dir, join(root, 'cycle'), 'junction');
      symlinkSync(join(dir, 'workspace/node_modules'), join(root, '.store-link'), 'junction');
      const metadata = join(dir, 'metadata');
      writeFileSync(metadata, '');
      expect(findPackageCopies(metadata, 'prosemirror-model')).toEqual([]);
      try {
        symlinkSync(metadata, join(root, '.modules.yaml'), 'file');
      } catch (error) {
        // Windows file symlinks require Developer Mode or elevated privileges.
        if (process.platform !== 'win32' || (error as NodeJS.ErrnoException).code !== 'EPERM') {
          throw error;
        }
      }
      const alias = join(root, 'another/node_modules');
      mkdirSync(alias, { recursive: true });
      symlinkSync(paths[0], join(alias, 'prosemirror-model'), 'junction');
      expect(findPackageCopies(root, 'prosemirror-model').sort()).toEqual(
        paths.map((path) => realpathSync(path)).sort(),
      );
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it.each(SINGLE_COPY_PACKAGES)('resolves %s to exactly one installed copy', (name) => {
    const copies = findPackageCopies('node_modules', name);

    if (copies.length > 1) {
      const versions = copies.map((path) => {
        try {
          const { version } = JSON.parse(readFileSync(join(path, 'package.json'), 'utf-8'));
          return `${path} (${version})`;
        } catch {
          return path;
        }
      });
      throw new Error(
        `Found ${copies.length} copies of ${name}:\n${versions.join('\n')}\n` +
          `Remove the old nested entries from bun.lock, or add/fix "${name}" in package.json's "overrides" block, then re-run the sync-lockfiles skill.`,
      );
    }

    expect(copies).toHaveLength(1);
  });
});
