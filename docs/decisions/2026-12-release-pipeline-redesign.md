# Release pipeline redesign (TODO-0218)

- Date: 2026-12-28
- Status: Accepted
- Supersedes: DEC-016 (two-round pre-tag CI + rebuild on tag) and DEC-024 (rejecting split macOS universal build when arm64 runners took 14 min) in [`docs/archive/2026-12-13-pipeline-optimization-decisions.md`](../archive/2026-12-13-pipeline-optimization-decisions.md)
- Reference: [`docs/explorations/2026-12-28-release-process-feedback.md`](../explorations/2026-12-28-release-process-feedback.md), [`docs/plans/2026-12-28-release-process-speedup-plan.md`](../plans/2026-12-28-release-process-speedup-plan.md)

## Context

The 0.12.0 release took 164 minutes from final commit to GitHub public (201 minutes from release request). Three structural causes dominated the critical path:

1. `release.yml` built the macOS universal binary serially on `macos-26-intel` with Fat LTO (~41–44 min per run) and built the exact same commit twice (once for RC testing, once again on tag push).
2. `nix/package.nix` used a fixed-output `npmDepsHash` that broke on every version bump in `package-lock.json`, forcing a second CI round.
3. `ci.yml` rebuilt macOS and Windows on the release commit while `release.yml` was also building them, and Partner Center status checks relied on a slow browser round-trip.

## Decisions

1. **100% GitHub-hosted split macOS universal build with native `tauri bundle` (supersedes DEC-024):**
   `release.yml` compiles `aarch64-apple-darwin` and `x86_64-apple-darwin` in parallel on `macos-26-intel` (`bun run tauri build --no-bundle --target <arch>`), then joins them in `bundle-macos-universal` via `lipo -create`, `chmod +x`, and `bun run tauri bundle --target universal-apple-darwin --ci` (which handles inside-out ad-hoc signing and DMG creation natively without custom signing scripts), verifying `lipo -archs` and `codesign --verify --deep --strict` on the mounted DMG. Measured total RC run wall time in Trial 4 (run `52412272094`): **20m 50s** (down from 46–51 min). Self-hosted runners on the public repo remain rejected for security; returning to `macos-latest` arm64 remains a manual review trigger after 3 consecutive `macos-capacity.yml` passes.
2. **Thin LTO for `[profile.release]`:**
   Root `Cargo.toml` switches `[profile.release]` from `lto = true` to `lto = "thin"`, and `scripts/benchmark-pair.mjs` no longer forces `CARGO_PROFILE_BENCH_LTO=true`. Trial 2 measured a **36.42%** compile-time reduction (`383.5 s` → `243.8 s`), with `+9.11%` binary size (`24.82` → `27.08 MiB`) and `+26.39%` (`+1.0 ms` absolute) on `entry/save_image` (all other non-noisy metrics within `-1.6%` to `+2.0%`). The maintainer explicitly waived the `< 5%` gate to keep the compile-time savings needed for the 5× P1 target.
3. **One-step strict promotion on tag push (`release-promote.yml`, supersedes DEC-016):**
   `release.yml` is `workflow_dispatch`-only, names RC artifacts with the `package.json` version, signs Windows during the RC build (`sign_windows=true`, uploading `release-artifacts-windows`; unsigned runs upload `release-artifacts-windows-unsigned`), and keeps the exact `Build Release (windows)` job name for `msstore-publish.yml`. Pushing annotated tag `vX.Y.Z` (carrying `rc_run_id` and all 5 verified SHA-256 digests) triggers `release-promote.yml`, backed by `scripts/release-promote-verify.mjs` (verifying workflow name, `master` branch, green status, commit SHA, signed Windows artifact bundle, and all 5 SHA-256 digests with no untested rebuild fallback). `release-promote.yml` also supports `workflow_dispatch` recovery from `master` while a release is unpublished.
4. **No release build cache:**
   GitHub Actions evicts unused caches after 7 days while release gaps are 9–16 days; keeping release builds cache-free preserves clean-room provenance and avoids touching the 10 GiB cache quota.
5. **Nix `importNpmLock` without `npmDepsHash`:**
   `nix/package.nix` uses `importNpmLock` and `importNpmLock.npmConfigHook` (with `--legacy-peer-deps`), retiring `scripts/release-nix-hash.mjs`. Verified on PR #470 before (`52403345849`) and after (`52407048590`) a version-only `package-lock.json` bump.
6. **Lean release-commit CI (`ci.yml`):**
   When `github.event_name == 'push' && github.ref == 'refs/heads/master'` and the commit subject matches `^chore\(release\): [0-9]+\.[0-9]+\.[0-9]+$`, `build-other` skips the duplicate CI Windows build and runs macOS Clippy-only (~8 min), keeping parallel wave concurrency (~12 jobs / 3 macOS) safely under GitHub Free limits (20 jobs / 5 macOS).
7. **Partner Center REST API status check and pre-publish guard:**
   `scripts/msstore-check.mjs` + `.github/workflows/msstore-check.yml` check pending submissions and live versions on `ubuntu-latest` in < 1 min (measured 29 s on run `52409872286`, zero `FileUploadUrl` or secret output), and `msstore-publish.yml` runs the same `--fail-on-pending` guard right before `msstore publish`. The browser check remains documented as fallback.
8. **Single-commit preflight, daily `cargo audit`, master Flatpak bundle artifact, and quick smoke tier:**
   `scripts/release-preflight.mjs` accepts local prep commits ahead of `origin/master` and validates `latest-changelog.md`; `.github/workflows/cargo-audit.yml` runs daily; `ci.yml` uploads `mini-diarium-flatpak-x86_64` on `master` pushes only; reusable quick-smoke scripts are committed under `.agents/skills/runbooks/skills/installed-app-tests/scripts/`.
