# Notes — 2026-12-02-integrate-dependency-pull-requests-plan.md

Append-only evidence and run ledger for [2026-12-02-integrate-dependency-pull-requests-plan.md](2026-12-02-integrate-dependency-pull-requests-plan.md), written by `plan-status.py note`. The plan keeps at most 3 result lines per task.

- 2026-12-02 21:22 UTC — Task 7: Actionlint passed; local commit 3e37011. GitHub workflow execution still pending.
- 2026-12-02 21:22 UTC — Task 2: Both lockfiles resolve cross-spawn 7.1.2 with complete npm integrity fields; Nix hash stale because Nix is unavailable.
- 2026-12-02 21:27 UTC — Task 2: Committed npm changes as 84b63f7; npmDepsHash remains stale and requires Nix or post-push CI.
- 2026-12-02 21:28 UTC — Task 6: Workspace tests, clippy, and custom-protocol build passed; env_logger deferred for Windows lockfile churn.
- 2026-12-02 21:33 UTC — Task 6: cargo test --workspace passed; custom-protocol build and clippy passed.
- 2026-12-02 21:33 UTC — Task 9: Type-check, lint (16 warnings), 1371 frontend tests, workspace tests, format checks, production build and local E2E (6/6 specs) passed. CI and Nix hash remain pending.
- 2026-12-02 22:18 UTC — Task 2: Portable Nix in WSL calculated the same hash using nixpkgs current and flake-locked 331800de: sha256-St/J6Zq+v62o6GTFSm2m+ONpS5us94swz6MHSWKblGI=.
- 2026-12-02 22:22 UTC — Task 9: Rootless Nix dry-run succeeded, but full Nix build and GitHub workflows were not run; portable setup was temporary.
- 2026-12-02 22:22 UTC — Task 9: Removed the isolated /tmp/fenmark-nix-task environment after verification.
- 2026-12-02 22:33 UTC — Task 6: PR 395 resolution plus rusqlite preserved Windows/WebView references; cargo metadata --locked, workspace tests, clippy and custom-protocol build passed.
- 2026-12-02 22:36 UTC — Task 6: Release build and local E2E passed after the reviewed env_logger update: 6/6 specs.
