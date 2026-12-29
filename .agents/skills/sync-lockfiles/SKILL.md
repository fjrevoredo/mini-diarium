---
name: sync-lockfiles
description: |
  Regenerate both npm lockfiles after any manual change to package.json. Use this skill when
  the user has added, removed, or bumped a dependency in package.json and needs bun.lock and
  package-lock.json kept in sync. Triggers: "sync lockfiles", "update lockfiles", "I edited
  package.json", "regenerate lockfiles". Distinct from apply-dependency-prs, which handles
  the PR-discovery workflow — this skill handles lockfile sync only.
---

When `package.json` changes, both lockfiles must be updated and committed together:

| File | Used by |
|------|---------|
| `bun.lock` | Dev workflow |
| `package-lock.json` | Flathub `flatpak-node-generator` (offline Linux build) and Nix `importNpmLock` (`nix/package.nix`) |

## Steps

1. Regenerate `bun.lock`:
   ```bash
   bun install
   ```

2. Regenerate `package-lock.json`:
   ```bash
   npm install --package-lock-only --legacy-peer-deps
   ```
   In PowerShell, use `npm.cmd` if script execution is disabled.

3. Commit `package.json`, `bun.lock`, and `package-lock.json` together. `nix/package.nix` reads
   integrity hashes directly from `package-lock.json` via `importNpmLock`, so no separate Nix
   hash update is needed.

## Why `--legacy-peer-deps`

`eslint-plugin-solid` declares a peer of `eslint@^9` but the project uses `eslint@10`. bun
resolves this silently; npm does not. The flag is required or `npm install` errors out.

## Gotcha

Never commit only one lockfile. `package-lock.json` is required by Flathub's
`flatpak-node-generator` and Nix's `importNpmLock` to resolve npm dependencies offline. A
stale or missing `package-lock.json` causes both the Flathub and Nix CI builds to fail.
