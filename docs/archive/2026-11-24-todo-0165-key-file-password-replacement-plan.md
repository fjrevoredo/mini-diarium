# TODO-0165 Key File Password Replacement

## Metadata

- Plan Status: COMPLETED
- Plan Format: manual-planning v2.1.0
- Template: simple
- Tracking: untracked (locally excluded)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-11-25 20:52 UTC
- State: All 6 tasks complete. Pre-commit, build, git diff --check and live Final Verification passed on 2026-11-25. Changes are uncommitted in the working tree.
- Green / Red: bun run pre-commit (15 checks), bun run build, git diff --check, live desktop verification
- Next runnable: none
- Live environment: none (dev app stopped, sandbox removed)
- Next IDs: Task 7; DEC-010
- Risks: bun run test:e2e:local not run locally: msedgedriver download failed (DEC-009); CI E2E lanes must confirm
- Stop: done

## Context For A Clean Session

- Repository: `D:/Repos/mini-diarium`, branch `master`, clean at `803d060` before plan creation (`git status --short --branch` and `git rev-parse --short HEAD`).
- Stack: Rust Cargo workspace, SQLite, Tauri v2 and SolidJS. See `Cargo.toml`, `package.json` and `CLAUDE.md § Execution Environment`.
- Tests: `cargo test --workspace` and `bun run test:run`. Lint: `cargo clippy --workspace --all-targets -- -D warnings` and `bun run lint`. Build: `bun run build`.

| Fact | Value | Evidence |
| --- | --- | --- |
| Origin | The backlog asks for a maintainer decision. The issue owner committed to shipping a fix. | `docs/todo/TODO.md:40`, [issue #390 and maintainer comment](https://github.com/fjrevoredo/mini-diarium/issues/390#issuecomment-7139031701) |
| Existing behavior | Change Password verifies the current password, then replaces the wrapped key in the password slot. Removing an auth method also requires the current password when a password slot exists. | `src-tauri/src/commands/auth/auth_core.rs:367`, `src-tauri/src/commands/auth/auth_slots.rs:120`, `src/components/overlays/preferences/ChangePasswordForm.tsx:45` |
| Reusable proof | The key-file parser and keypair lookup/unwrap primitives exist. The multi-auth helper also updates last-used timestamps. | `src-tauri/src/commands/auth/auth_core.rs:29`, `src-tauri/src/commands/auth/auth_core.rs:102`, `crates/mini-diarium-core/src/db/queries/auth_slots.rs:19` |
| Session identity | The existing helper can bind delayed work to one open connection, including across a lock and reopen of the same path. | `src-tauri/src/commands/auth/mod.rs:186` |
| Policy | Single-method unlock checks Require All Authentication Methods. The existing settings toggle can disable it in an unlocked session. The current policy getter conflates SQL read errors with missing settings. | `src-tauri/src/commands/auth/auth_core.rs:189`, `src-tauri/src/commands/auth/auth_policy.rs:13`, `crates/mini-diarium-core/src/db/queries/db_settings.rs:40` |
| Snapshots | Snapshots retain the authentication slots captured at creation. | `website/docs-src/09-backups.md:124`, `crates/mini-diarium-core/src/backup/restore.rs:491` |

### Hard constraints

1. Require a fresh backend proof against the active journal's registered slot. Session access, public-key matching and successful unwrap alone each leave a gap. Compare the unwrapped master key with the open connection's master key inside core.
2. Refuse key-file replacement while Require All Authentication Methods is enabled or the backend cannot establish eligibility. A UI flag alone would permit direct IPC to bypass policy. See `SECURITY.md § Threat Model` and `docs/decisions/2026-05-settings-storage-taxonomy.md`.
3. Replace only the existing password slot in one database write. Deleting and re-adding it creates a failure window. Reuse the same master key to preserve entry readability and registered credentials. See `SECURITY.md:38`.
4. Keep file contents and master keys backend-only and out of logs. Use the guarded native dialog and clear transient UI state on close, lock or journal change. See `CLAUDE.md § Security Rules` and `src/CLAUDE.md § Gotchas`.

## Goal

Allow a user who forgot their password to set a new one from Preferences after freshly presenting a registered key file that can independently unlock their active journal.

## Scope

- Reproduction, maintainer policy decision, backend authorization and atomic replacement, localized Preferences flow, tests, and user documentation.

## Non-Goals

- Password-slot removal via key file, changes to the existing password-change route, new recovery methods, master-key rotation, schema changes, and rewriting snapshots.

## Assumptions

- Proposed policy uses the effective Require All Authentication Methods setting at submission. The existing explicit disable workflow stays available. Approval must cover that distinction. See `src-tauri/src/commands/auth/auth_policy.rs:13`.
- Offer key-file proof regardless of how the currently unlocked session was opened. Fresh proof establishes authority for each replacement.

## Open Questions

None. The maintainer approved the policy and the extension rule on 2026-11-25 (DEC-001, DEC-002).

## Tasks

### Task 1: Reproduce and record the policy decision

- Status: COMPLETED
- Depends On: none
- Objective: Establish the baseline on a disposable journal and record the authorized policy.
- Steps:
  1. Create a password-protected test journal with a registered key file and a synthetic entry. With Require All Authentication Methods off, lock, reopen with the key file, and confirm that both Change Password and password-slot removal require the current password.
  2. Record the result and maintainer decision in the Decision Log. If the maintainer declines, stop the feature work and record the disposition of issue #390 and TODO-0165.
- Validation: Record the observed behavior for both Preferences actions and the decision, including the existing policy toggle boundary.
- Notes: Use the `tauri-agent-dev` skill for real desktop verification with isolated app data.

### Task 2: Implement backend proof and password-slot replacement

- Status: COMPLETED
- Depends On: 1
- Objective: Accept fresh key-file proof only when it authorizes replacement on the current live journal.
- Steps:
  1. Add focused Rust regression tests against the production command helper and core operation. Cover success with a synthetic entry and original snapshot. Reopen the live journal separately with the new password and registered key file, read the entry with each, and verify rejection of the old password. Open the earlier snapshot with its original credentials.
  2. Cover locked state, a stale request after lock/reopen or journal switch, Require All Authentication Methods enabled, no password slot, an empty new password, and missing, unreadable, oversized, malformed, unsupported-extension or unregistered keys. Include a matching slot whose wrapped key cannot authenticate the active master key. Assert rejected attempts preserve all slots and the old password. Exercise a forced SQL update failure and a zero-row update using a disposable core fixture. On success, assert the password slot keeps its ID, label and creation time, and all other slots are byte-identical.
  3. Add table-driven policy tests. Allow replacement only when `require_all_auth` is absent or exactly `"false"` **and** `require_all_auth_mac` is absent **and** the active journal's legacy `config.json` flag reads as false. Refuse when the flag is `"true"` (with any MAC state), when a MAC exists without a flag (partial disable), when any `db_settings` read fails, when the flag has any other value, and when `config.json` cannot be read or parsed. Cover a successful explicit disable through `set_require_all_auth(false)` as the allowed case.
  4. Add a dedicated Tauri command under the existing auth group and register it alongside `change_password` in `src-tauri/src/lib.rs:347`. Wrap the new password in zeroizing ownership before the first fallible step. Reject an empty password in the backend. Capture session identity before background file work and recheck with `with_same_session` before mutation. Harden the one shared reader `read_private_key_from_file` (`auth_core.rs:29`) in place instead of adding a second reader; its doc comment forbids a second copy of the checks, and it also serves the unlock paths and snapshot inspection. Read at most 1 KiB into a zeroizing buffer, keep the existing hex format with leading and trailing whitespace trimmed, and return a fixed-size zeroizing secret that is moved, not copied, into the proof operation. Update its existing callers and keep their tests green. Apply the `.key`/`.txt` extension allowlist (DEC-002) in the new command only, so existing unlock behavior stays unchanged. Follow the `change_password` concurrency pattern for the Argon2 wrap, use the canonical `"Journal must be unlocked"` / `"Journal state lock failed"` errors, and never `.unwrap()` a mutex. Log only a fixed success message: no path, slot label, or key material.
  5. Add a narrow operation to the core auth facade. Under the active session guard, establish the policy with new fallible, read-only lookups that return `Result<Option<String>, _>` and do not use the lossy `get_db_setting_conn` (`db_settings.rs:40`). Find the matching keypair slot, unwrap and verify the active master key with `subtle::ConstantTimeEq` (already in `Cargo.lock` through the crypto crates; add it as a direct dependency rather than hand-rolling a comparison, per non-negotiable #2), wrap it with the new password, then update the existing password row with `WHERE id = ? AND slot_type = 'password'` and require exactly one affected row. Do not change `update_auth_slot_wrapped_key` callers; add a checked variant or check the count in the new path. Keep verification free of slot timestamp writes so failed attempts leave credentials intact. Expose a matching read-only eligibility query for the open session that uses the same policy function. Document both in `crates/mini-diarium-core/API.md`.
  6. Extend the snapshot fixture: take a snapshot after replacement and verify it opens with the new password and the registered key file, and not with the old password.
- Validation: See new regression tests fail before the implementation and pass afterward. Run `cargo test --workspace auth` and the focused core tests by name.
- Notes: Reuse the existing password wrap parameters and secret types. Do not open a second database connection to prove the credential, since normal unlock can trigger migration or timestamp writes.

### Task 3: Add key-file proof to Preferences

- Status: COMPLETED
- Depends On: 2
- Objective: Provide a localized path to select a key file and submit a replacement password.
- Steps:
  1. Add typed IPC wrappers in `src/lib/tauri/auth.ts` for the command and the eligibility query. Extend the existing Change Password form with a current-password or registered-key-file choice. Derive the option only from the session-bound eligibility query from Task 2, not from `peekAuthSlotTypes()` (its policy read is lossy). Keep the option hidden while eligibility loads or after an eligibility error. Keep the old-password flow as the default.
  2. Use `src/lib/dialog.ts` for the native picker with the approved extension filter, and pass only the path and new password to IPC. Preserve password confirmation and the snapshot warning. Handle cancel, submission in progress and sanitized failures. Tag eligibility requests, picker results and submissions with a form generation token; drop any late result whose token is stale. Bump the token and reset passwords and the selected path when the modal closes, the journal locks or changes, the policy toggle changes, the proof method changes, or submission succeeds.
  3. Add focused tests in `ChangePasswordForm.test.tsx`, `PreferencesSecurityTab.test.tsx`, and `src/lib/tauri/auth.test.ts`. Verify eligibility including loading and error states, a late eligibility response, successful submission, cancellation, stale dialog completion, a late submission result after a journal switch or reopen, password confirmation, duplicate-submit prevention, and error handling. Add translated copy and test new error mappings.
- Validation: Run `bun run test:run -- ChangePasswordForm PreferencesSecurityTab auth.test errors` and `bun run validate:locales`.
- Notes: Follow `src/CLAUDE.md § Gotchas` and use `mapTauriError` at the command boundary.

### Task 4: Update user documentation and changelog

- Status: COMPLETED
- Depends On: 3
- Objective: Explain eligibility, the replacement flow and the credentials required for earlier snapshots.
- Steps:
  1. Update `website/docs-src/07-preferences.md:86`, `website/docs-src/10-faq.md:12`, and `website/docs-src/09-backups.md:124`. Clarify that earlier snapshots retain their original slots, including any key file registered when they were taken. Explain that a new password applies to the live journal and snapshots made after the change. Distinguish three cases: opening a snapshot on its own, restoring it while unlocked, and unlocking the restored journal later. State that a whole-journal restore reinstates the snapshot's captured credentials and policy, so restoring a snapshot from before the password change brings back the old password, and restoring one from before key-file registration can lock the user out at the next lock. Correct the FAQ's description of the password wrapping the journal master key.
  2. Update `SECURITY.md`. In Known Security Limitations (`SECURITY.md:90`), keep "no recovery if you lose all credentials" and add that a registered key file can replace the password. In the Threat Model, state the new authority honestly: anyone who holds a registered key file can now set a new password, so they can lock a password-only owner out, and the password gates on `register_keypair` and `remove_auth_method` are friction, not a security boundary, against a key-file holder (DEC-004). Advise users to revoke a key file they suspect is copied, and note that earlier snapshots keep the owner's original password.
  3. Update the `security-stance` skill (`.agents/skills/security-stance/SKILL.md` §2 row 3 and §5) to state the peer-credential model (DEC-003). Row 3 enforcement becomes: no path regains access without a registered credential, no master key in recoverable form, and no third party. Every re-wrap of a slot needs fresh proof of a registered credential for the active journal. An unlocked session alone is enough only to add the first password (`register_password`). Name the new command, its fresh-proof requirement and its Require All refusal. Record the two remaining password-only gates as a known asymmetry and point to the follow-up TODO. Without this update, the skill tells future agents to refuse the feature.
  4. Add an Unreleased entry in `CHANGELOG.md` that describes the feature as password replacement through an existing registered key file, not as a new recovery method. Include a `### Security` note on the expanded key-file authority.
  5. Regenerate website output with `bun run website:build-static` from PowerShell and review generated changes.
- Validation: Source and generated documentation agree with the approved policy and the live and snapshot tests.
- Notes: Record TODO completion only after integrated verification.

### Task 5: Clean up temporary artifacts

- Status: COMPLETED
- Depends On: 4
- Objective: Remove data created solely for implementation and verification.
- Steps:
  1. Remove disposable local journals, key files, snapshots, scratch logs or fixtures created for the task after their last use. Keep maintained regression fixtures and generated documentation.
- Validation: Inspect `git status --short` and the diff for intended changes only. Use self-cleaning fixtures for Task 6.
- Notes: Preserve user files and unrelated changes.

### Task 6: Verify and close the TODO

- Status: COMPLETED
- Depends On: 5
- Objective: Validate the integrated behavior and complete the backlog record.
- Steps:
  1. Run the pre-flight and final verification checks. Record results in this plan.
  2. Use the TODO-manager skill to add the follow-up TODO from DEC-004: make `register_keypair` and `remove_auth_method` accept fresh proof of any registered credential, not only the password. Put its ID in the skill and `SECURITY.md` text from Task 4.
  3. Use the TODO-manager skill to mark TODO-0165 complete and archive it after verification. Follow `docs/best-practices/POST_TASK_BEST_PRACTICES.md § Summary Template`.
- Validation: Checks pass and TODO-0165 has a dated archive entry.
- Notes: Report any check blocked by the local environment.

## Project Gates

- Maintainer approval of the Approval Gate policy: granted 2026-11-25 (DEC-001, DEC-002).
- Before completing, follow the repository post-task checklist and the security-stance test requirements. Review the core facade and IPC error sanitization.

## Pre-flight Checks

- [x] `bun run pre-commit` for repository lint, type, format, locale, workspace tests and coverage checks. Passed 2026-11-25 (15 checks; patch coverage 96.0%).
- [x] `bun run build` — passed 2026-11-25.
- [ ] `bun run test:e2e:local` — BLOCKED by the environment (DEC-009).
- [x] `git diff --check` — clean 2026-11-25.

## Decision Log

Entries live in `docs/plans/2026-11-24-todo-0165-key-file-password-replacement-decisions.md` (13 entries).
The timing rule is unchanged: write an entry before moving to the next task.

## Final Verification

With an isolated desktop test journal, reproduce the original problem, then run the new flow using a freshly selected registered key file. Lock and reopen separately with the new password and the registered key file, verify entry readability both times, and verify the old password fails. Verify an earlier snapshot with its captured credentials. Restore a snapshot while unlocked, lock, and confirm which credentials the restored journal now requires; confirm the pre-restore safety snapshot opens with the replacement password. Repeat with an unregistered key and with Require All Authentication Methods enabled, and show that rejected replacements preserve the original password. Verify the original password-based change flow and the removal guard.

**Result (2026-11-25): PASSED** in an isolated tauri-agent-dev sandbox (port 9333, synthetic journal and entry, test key files in the session scratchpad, all deleted afterwards). Driven through a CDP `Runtime.evaluate` helper (agent-browser is not installed); the replacement itself ran through the rendered Preferences → Security form, with only the native file picker faked through `fetch` interception.

- Original problem: `change_password` with a wrong current password → "Incorrect current password".
- Refusals, original password kept (`verify_password` old OK, new refused): unregistered key → "Key file does not match any registered key"; `.pem` → extension error; empty password → refused; Require All on → `can_replace…` false and policy error; after an explicit disable → `can_replace…` true.
- UI: proof-method radios shown; picker label "No file selected" → "reg.key"; submit → `replace_password_with_key_file` ok, success message, no error.
- Lock: old password → "Incorrect password"; new password → unlock, entry readable; lock; key file → unlock, entry readable.
- Earlier snapshot: `check_backup_credentials` differs_from_live true; opens with the old password and the key file, not the new password; entry listed.
- Restore of that snapshot while unlocked: safety snapshot taken. After lock, the restored journal refuses the new password and opens with the old password and the key file. The safety snapshot opens with the new password (entry listed), not the old one.
- Original change flow: `change_password` old → third password OK. Removal guard: no password → refused; wrong password → refused; key slot removed with the password; last slot → "Cannot remove the last authentication method"; `can_replace…` then false.

## Approval Gate

The maintainer must approve this plan and explicitly approve fresh proof of an active journal's registered key file as authority to replace its password when the effective policy allows single-method unlock. This includes journals where the user explicitly disabled Require All Authentication Methods via the existing workflow. Any uncertain or partial policy state refuses the replacement (Task 2, step 3).

The maintainer must also choose the key-file extension rule for the new picker and command. Proposed: accept `.key` and `.txt` only (the security-stance skill requires an allowlist), and keep the unlock picker unchanged. The alternative matches the unlock picker, which also offers "All files". Record both decisions before implementation.

## Plan Self-Check

Run on 2026-11-24 with `python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-11-24-todo-0165-key-file-password-replacement-plan.md --strict`.

```text
0 error(s), 0 warning(s)
```

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Update the Resume block with `plan-status.py` before stopping.
- Set task status before starting and after validation passes. Record material deviations before starting the next task.
