---
name: sync-lockfiles
description: |
  Regenerate both npm lockfiles after any manual change to package.json. Use this skill when
  the user has added, removed, or bumped a dependency in package.json and needs bun.lock and
  package-lock.json kept in sync. Triggers: "sync lockfiles", "update lockfiles", "I edited
  package.json", "regenerate lockfiles". Distinct from apply-dependency-prs, which handles
  the PR-discovery workflow — this skill handles lockfile sync only.
---

When `package.json` changes, two lockfiles and the Nix dependency hash must all be updated and
committed together:

| File | Used by |
|------|---------|
| `bun.lock` | Dev workflow |
| `package-lock.json` | Flathub `flatpak-node-generator` (offline Linux build) |
| `nix/package.nix` (`npmDepsHash`) | Nix build (`nix build .#default`, `.github/workflows/nix.yml`) |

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

3. Refresh `npmDepsHash` in `nix/package.nix` (in the `frontend = buildNpmPackage { ... }` block):
   - **Linux with Nix:** run `nix run nixpkgs#prefetch-npm-deps -- package-lock.json` and paste
     the printed hash.
   - **Windows with WSL:** follow [the rootless WSL procedure](../../../docs/NIX_WINDOWS_WSL.md)
     to calculate the hash locally.
   - **No working local Nix:** after an authorized push, obtain the hash from the Nix CI failure,
     commit the correction, and verify CI on the follow-up commit.

4. Commit `package.json`, `bun.lock`, `package-lock.json`, and `nix/package.nix` together when
   the hash is available locally. If CI supplies it, the hash follows in the step 3 follow-up commit.

## Why `--legacy-peer-deps`

`eslint-plugin-solid` declares a peer of `eslint@^9` but the project uses `eslint@10`. bun
resolves this silently; npm does not. The flag is required or `npm install` errors out.

## Gotcha

Never commit only one lockfile. `package-lock.json` is required by Flathub's
`flatpak-node-generator` to resolve npm dependencies during the offline Flatpak build. A
stale or missing `package-lock.json` causes the Flathub CI build to fail.

A changed `package-lock.json` without a matching `npmDepsHash` breaks `nix build .#default`. The
Nix CI workflow fails on it and prints the correct hash; it does not commit the fix by itself.
