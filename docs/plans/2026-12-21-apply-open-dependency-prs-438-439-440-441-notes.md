# Notes — 2026-12-21-apply-open-dependency-prs-438-439-440-441-plan.md

Append-only evidence and run ledger for [2026-12-21-apply-open-dependency-prs-438-439-440-441-plan.md](2026-12-21-apply-open-dependency-prs-438-439-440-441-plan.md), written by `plan-status.py note`. The plan keeps at most 3 result lines per task.

- 2026-12-21 14:53 UTC — Task 1: Resolved local npm versions: @lucide/solid 1.94.0, marked 18.4.2, @playwright/test 1.66.1, typescript-eslint 8.76.0, vite 8.4.5; Tiptap 3.35.2, UnoCSS 66.14.0, Vitest 5.1.2; lockfile checks and frozen install pass; CI Playwright pins set to 1.66.1.
- 2026-12-21 14:59 UTC — Task 2: npmDepsHash refreshed locally via nix-portable to sha256-gzqQd0MQQe0R8Y2a3cMOiok0TOUT2Dny5XQ1/o1ZRdc=.
- 2026-12-21 15:05 UTC — Task 6: Used PR #438 exact Cargo.lock at 3688dac0 after fresh cargo update changed windows-sys edges and tempfile getrandom; metadata --locked, cargo test --workspace, and custom-protocol build pass.
- 2026-12-21 15:05 UTC — Task 7: Applied PR #439 action pin diff; actionlint passed on all 8 changed workflows and gh workflow view ci.yml parsed.
- 2026-12-21 15:15 UTC — Task 5: Vitest 136 files / 1597 tests passed; local E2E 8/8 spec files passed.
- 2026-12-21 15:16 UTC — Task 8: Created commits 01387ef2 (npm), 628d6a74 (Cargo), 3482a9bd (Actions), e1f5a7c5 (CHANGELOG); ci.yml pins split between npm and Actions commits.
