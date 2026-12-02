# Code Scanning Alerts Review - 2026-12-02

**Date:** 2026-12-02
**Scope:** All 126 open GitHub code scanning alerts on `fjrevoredo/mini-diarium` (CodeQL, default setup).
**Validation performed:** full alert inventory via `gh api`, line-level inspection of all 126 alerts against commit `28cd742` (current `origin/master`), confirmation of the `#[cfg(test)]` module boundary above every test location, and a scan of production crypto/auth code for hex or long literal key material (0 hits).
**Previous review:** [2026-10-11-code-scanning-alerts-review.md](2026-10-11-code-scanning-alerts-review.md).

## Summary

All **126 open alerts are false positives**. No alert points at a real secret or vulnerability.

- 125 are `rust/hard-coded-cryptographic-value`: 124 in test-only code and 1 in production code where a zero-filled buffer is immediately overwritten from the OS CSPRNG.
- 1 is `js/incomplete-url-substring-sanitization` in the release verification script, where no untrusted URL is sanitized, fetched, or redirected.

All 126 were dismissed with reason `used in tests` (124) or `false positive` (2).

## Inventory

| Rule | Open | State after review |
|------|------|--------------------|
| `rust/hard-coded-cryptographic-value` | 125 | Dismissed: 124 `used in tests`, 1 `false positive` |
| `js/incomplete-url-substring-sanitization` | 1 | Dismissed: 1 `false positive` |

History at review time: 764 total (126 open, 441 previously dismissed, 197 fixed).

The 125 Rust alerts were created on 2026-12-01 by the scan of the v0.9.0 release. The encryption-key replacement feature added many test journal passwords, and each literal that reaches a password parameter produces one alert.

## Per-rule findings

### `rust/hard-coded-cryptographic-value` (125)

CodeQL does not honour `#[cfg(test)]` gating for Rust, and CodeQL has no alert suppression comments for Rust ([github/codeql#21637](https://github.com/github/codeql/issues/21637)). The rule therefore flags every literal that reaches a password or salt parameter, including throwaway test fixtures.

#### A. Test modules - 124 alerts

Each test module starts at the line noted. The flagged values are dummy passwords for a journal in a `tempfile` path, or fixed test salts and nonces.

| Alerts | Location | Test module starts | Values |
|--------|----------|--------------------|--------|
| #524, #534-#562 | `crates/mini-diarium-core/src/auth/rotate_tests.rs` (lines 55, 161, 232, 314, 372, 392, 401, 411, 455, 457, 468-470, 519, 521, 538, 557, 569, 570, 575, 584, 592, 594, 607, 611, 623, 625, 653, 677) | file is test-only (`#[cfg(test)] #[path] mod tests;` at `rotate.rs:546`) | `"pw"`, `"wrong"`, `"other"`, `"late-pass"` |
| #569-#593, #629 | `crates/mini-diarium-crypto/src/auth/password.rs` (lines 275, 291, 292, 299-301, 310, 312, 323, 324, 336, 343, 397-399, 417, 418, 424, 431, 438, 448, 485, 491, 502) | line 236 | `"pw"`, `"password"`, `"correct_password"`, `"wrong_password"`, `"old_password"`, `vec![7u8; salt_len]`, `[0u8; 3]` |
| #505-#521 | `crates/mini-diarium-core/src/auth/replace_password.rs` (lines 174, 214, 245, 266, 272, 333, 339, 347, 354, 368, 382, 393, 414, 427, 441, 511, 518) | line 116 | `"old-pass"`, `"new-pass"`, `"pw"` |
| #612-#627 | `src-tauri/src/commands/auth/auth_core.rs` (lines 1059, 1065, 1074, 1077, 1107, 1115, 1117, 1131, 1140, 1143, 1159, 1167, 1168, 1170, 1173) | line 639 | `"password"`, `"old"`, `"new"` |
| #594-#610 | `src-tauri/src/commands/auth/auth_replace.rs` (lines 207, 244, 263, 264, 276, 288, 304, 325, 331, 332, 371) | line 176 | `"old-pass"`, `"new-pass"`, `"other-pass"` |
| #522-#533 | `crates/mini-diarium-core/src/auth/upgrade.rs` (lines 134, 137, 143, 150, 152, 159, 161, 169, 171, 177, 184) | line 91 | `"pw"`, `"wrong"` |
| #596-#611 | `src-tauri/src/commands/auth/auth_rotate.rs` (lines 202, 223, 234, 259, 301, 307, 327) | line 149 | `"pw"` |
| #567, #568 | `crates/mini-diarium-core/src/db/schema/open.rs` (lines 442, 464) | line 407 | `"pw"` |
| #565, #566 | `crates/mini-diarium-core/src/db/schema/compat.rs` (lines 171, 175) | line 113 | `"pw"` |
| #563, #564 | `crates/mini-diarium-core/src/backup/restore.rs` (lines 607, 656) | line 342 | `"password"` |
| #536 | `crates/mini-diarium-core/src/backup/inspect.rs` (line 517) | line 371 | `"test_password"` |

`#[cfg(test)]` code is not compiled into a shipped binary, so none of these values can reach a release build.

#### B. Production code - 1 alert

- **#628** `crates/mini-diarium-crypto/src/auth/password.rs:137`

```rust
let mut salt = [0u8; V2_SALT_LEN];
OsRng.fill_bytes(&mut salt);
```

The array is a zero-filled buffer that the next line overwrites from the OS CSPRNG. The salt that reaches the KDF is random. No salt is hard-coded. This is the same pattern as alert #462 in the 2026-10-11 review, dismissed for the same reason.

An optional cleanup would also silence the rule:

```rust
let salt: [u8; V2_SALT_LEN] = rand_core::OsRng.gen();
```

Not applied: there is no functional or security need, and the alert is a false positive. Recorded here as an option only.

### `js/incomplete-url-substring-sanitization` (1)

- **#502** `scripts/release-verify.mjs:53` (the `legacy domain` check)

The script fetches `https://mini-diarium.com/` and asserts that the response body contains the substring `https://fenmark.app/`, as evidence that the legacy transition page links to the new domain. The value is used only in a boolean assertion. Nothing is fetched, redirected, or trusted based on it, so the CWE-20 concern does not apply.

The assertion is imprecise: a body containing `https://evil.example/?u=https://fenmark.app/` would pass it. An exact `href` match would close the alert as `fixed` and make the test stronger.

Applied in this review: `linksTo()` in `scripts/release-verify.mjs` now parses `<a href="...">` targets and compares them exactly, and `scripts/release-verify.test.mjs` covers the substring bypass. A request for `https://fenmark.app/` no longer matches `https://fenmark.app.evil.example/` or a URL that only embeds the target in its query string. The resulting scan closes #502 as `fixed`.

## Action taken

- All 126 alerts dismissed via `gh api` PATCH (`state=dismissed`): 124 with reason `used in tests`, #628 and #502 with reason `false positive`. Each dismissal comment references this record.
- `scripts/release-verify.mjs`: the legacy-domain check uses the new `linksTo()` exact-match helper instead of a substring test.
- `scripts/release-verify.test.mjs`: new test for the exact-anchor rule.
- Code scanning moved from default setup to advanced setup (`.github/workflows/codeql.yml` plus `.github/codeql/codeql-config.yml`) so that `paths-ignore` can exclude `crates/mini-diarium-core/src/auth/rotate_tests.rs`, which produced 29 of the 125 Rust alerts.
- First advanced run ([46958766873](https://github.com/fjrevoredo/mini-diarium/actions/runs/46958766873)) passed all four language jobs. Rust results fell from 403 to 374, exactly the 29 excluded alerts, no open alerts remained, and #502 closed as fixed.
- No TODO raised: every finding is a scanner false positive.

## Notes for future reviews

- Default setup is no longer configured: GitHub disabled it automatically when the advanced workflow reached `master`, and the first advanced run (46958766873) passed for all four languages. If default setup is ever re-enabled, it overrides this workflow, so do not re-enable it.
- The advanced workflow uses `build-mode: none` for all four languages, which is what default setup used for this repository. Rust needs no `cargo` build step.
- `paths-ignore` holds only `rotate_tests.rs`. Do not add production files: the remaining test code lives inside `#[cfg(test)]` modules of production source files, so a path exclusion there would hide production code.
- Rust has no `// codeql[...]` or `// lgtm[...]` suppression support, so inline suppression is not available.
- Expect new alerts whenever a feature adds test code that passes a literal password to `create_database`/`open_database`. Dismiss them with the same reasons and append to this record.
