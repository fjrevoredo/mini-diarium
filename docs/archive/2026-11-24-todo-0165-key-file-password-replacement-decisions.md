# TODO-0165 Key File Password Replacement — Decisions

Decision Log for `docs/plans/2026-11-24-todo-0165-key-file-password-replacement-plan.md`.

### DEC-001 — Key-file authority to replace the password

- Date: 2026-11-25
- Task: 1
- Decision: Approved by the maintainer on 2026-11-25: fresh proof of a registered key file for the active journal may replace its password when the effective policy allows single-method unlock, including after an explicit Require All disable. Any uncertain or partial policy state refuses.
- Rationale: A registered key file already unlocks the journal on its own; the change closes the forgotten-password lockout in issue #390 without storing a recoverable key, so non-negotiable #3 (no recovery once all credentials are lost) still holds. SECURITY.md and the security-stance skill must document the expanded key-file authority.

### DEC-002 — Key-file extension allowlist

- Date: 2026-11-25
- Task: 2
- Decision: Approved by the maintainer on 2026-11-25: the new picker and command accept .key and .txt only. The unlock picker stays unchanged.
- Rationale: The security-stance skill requires an explicit extension allowlist for new file-read paths; .key and .txt cover the files the app writes and the formats the unlock picker names.

### DEC-003 — Peer-credential model

- Date: 2026-11-25
- Task: 4
- Decision: Approved by the maintainer on 2026-11-25: every registered credential is a peer. Fresh proof of any registered credential for the active journal gives authority to re-wrap a slot. Recovery means access without any registered credential, and it stays forbidden: no master key in recoverable form, no third party.
- Rationale: This matches PHILOSOPHY.md:167, which is authoritative. The skill's rule that change_password is the only re-wrap made the password an implied senior credential that PHILOSOPHY.md does not state. A key-file holder can already read, export and delete all content, and earlier snapshots keep the owner's password, so the added lockout risk is small.

### DEC-004 — Remaining password-only gates

- Date: 2026-11-25
- Task: 6
- Decision: Approved by the maintainer on 2026-11-25: keep the password gates on register_keypair and remove_auth_method in TODO-0165. Document them as friction, not a security boundary. Add a follow-up TODO to make them accept fresh proof of any registered credential.
- Rationale: Keeps TODO-0165 small and its tests focused, and keeps the documentation honest about the two-step bypass while the follow-up removes the asymmetry.

### DEC-005 — Baseline reproduced in the live dev app

- Date: 2026-11-25
- Task: 1
- Decision: On 2026-11-25, in an isolated tauri-agent-dev sandbox (port 9333), a password journal with a registered key file and a synthetic entry was locked and reopened with the key file. change_password with a wrong current password returned 'Incorrect current password'. remove_auth_method on the password slot returned 'Password required ...' with no password and 'Incorrect password' with a wrong one. With Require All off, set_require_all_auth(true) then (false) both succeeded in the unlocked session. The maintainer decision is DEC-001 and DEC-002; the feature proceeds.
- Rationale: agent-browser is not installed on this machine, so the session drove the real backend through a CDP Runtime.evaluate helper that calls window.__TAURI_INTERNALS__.invoke. That exercises the real IPC commands but not the rendered form; the form's required current-password field is confirmed from ChangePasswordForm.tsx:35. Port 9222 was held by Brave, so the session used --port 9333.

### DEC-006 — App-layer red proof by mutation; toggle writes inlined in test

- Date: 2026-11-25
- Task: 2
- Decision: Core tests ran red against stubs (11 failed) then green (13). The app command tests were written in the same edit as the command, so their red proof is a mutation run: with the session binding, extension allowlist and fail-closed config read removed, 4 of 14 tests failed; restored, all pass. The explicit-disable test repeats the two db_settings deletes of set_require_all_auth(false), because that command takes State and has no inner helper.
- Rationale: Shows each guard test detects its guard without an unrelated refactor of auth_policy.rs.

### DEC-007 — UI tests red by mutation; eligibility also follows authMethods

- Date: 2026-11-25
- Task: 3
- Decision: The frontend tests were written with the form, so the red proof is a mutation run: with the generation and eligibility guards and the policy prop removed, 5 of 42 tests failed; restored, 117 focused tests pass. Eligibility is re-queried when authMethods() changes (a key file added or removed) without clearing typed fields; the full reset still runs only on open/close, lock, journal switch, policy toggle, proof-method change, and success.
- Rationale: Shows each stale-result guard is tested; the methods dependency keeps the option correct after the user adds a key file in the same Preferences session.

### DEC-008 — Follow-up TODO-0166 created during Task 4

- Date: 2026-11-25
- Task: 4
- Decision: Created TODO-0166 (DEC-004 follow-up) with todo-manager in Task 4, not Task 6, so SECURITY.md, CHANGELOG.md and the security-stance skill could cite its ID. Also added a 1 KiB key-file read row to the skill's §4 limits table.
- Rationale: The docs must name the follow-up ID; writing a placeholder and patching it later risks a stale reference.

### DEC-009 — Local E2E suite blocked by msedgedriver download

- Date: 2026-11-25
- Task: 6
- Decision: bun run test:e2e:local built the release app, then wdio failed: '[wdio] Failed to download msedgedriver 158.0.4370.33'. No driver listened on 127.0.0.1:4444, so every spec failed with ECONNREFUSED before any test step ran. No E2E spec touches the new flow; the result is recorded as blocked, not passed. CI runs the E2E lanes.
- Rationale: Environment block (driver download), not a code failure. The orchestrator rule says to record a blocked check and continue with the other checks.

### DEC-010 — Review fix: legacy flag read under the session guard

- Date: 2026-11-25
- Task: 2
- Decision: The legacy config.json flag is no longer captured before the key-file read. Both the mutation and the eligibility query read it inside the DB guard, immediately before core authorizes, with the new fallible config::load_legacy_require_all_auth_for_db_path. It matches the journal by the open session's database path (state.db_path, stable while unlocked), not by active_journal_id; an unreadable config or zero or several matching journals refuses. Replaces load_active_journal_legacy_require_all_auth. Tests: config breaks or flips to true between prepare and commit; active id names a different journal.
- Rationale: Code review blocker: a stale boolean let a config that broke or changed during the read still allow the replacement, and an active id for another journal could supply the wrong flag.

### DEC-011 — Review fix: zeroizing ownership on every crypto path

- Date: 2026-11-25
- Task: 2
- Decision: hash_password and verify_password take the password into Zeroizing before the first fallible step; derive_key_from_phc_hash keeps its full hash bytes in Zeroizing; PasswordMethod wrap and unwrap keep the wrapping key in Zeroizing, so error paths also wipe. Core copies the key-file secret from its Zeroizing buffer straight into PrivateKeyMethod and derives the public key with the new PrivateKeyMethod::public_key, so no plain by-value array is made. Blob format and key derivation unchanged; public APIs kept (one method added).
- Rationale: Code review: the password and the wrapping key were dropped without a wipe on error paths, and the private key passed through a plain [u8; 32].

### DEC-012 — Review fix: key-file read off the event thread

- Date: 2026-11-25
- Task: 2
- Decision: replace_password_with_key_file is now async and runs prepare (session id captured first, then the key-file read) and commit (with_same_session recheck, policy read, Argon2 wrap) on commands::run_blocking. set_require_all_auth gained set_require_all_auth_inner, and the explicit-disable test now enables and disables through it with a legacy true config flag, then replaces the password.
- Rationale: Code review: file I/O ran on the Tauri event thread, and the disable test duplicated the toggle's DB writes instead of exercising the production path. Supersedes the test note in DEC-006.

### DEC-013 — Review fix: key-file flow gated on current eligibility

- Date: 2026-11-25
- Task: 3
- Decision: The picker and submit are disabled, and their handlers return early, unless the latest eligibility answer is true; a failed refresh resets a selected key-file flow to the password flow. resetForm no longer clears isSubmitting; only the request's finally does, and the proof radios are disabled during a submission. onCleanup bumps both tokens so late results after unmount are dropped. Deferred-promise tests: refresh fails after selection; method switch during a pending submission; eligibility answer after unmount. The first two fail with the fixes reverted.
- Rationale: Code review: a selected path stayed usable during or after a failed refresh, and a method switch re-enabled submit while the first request was pending.

### DEC-014 — Capture the session before the worker is queued

- Date: 2026-11-25
- Task: 2
- Decision: replace_password_with_key_file captures the session id on command entry, before run_blocking, and passes it through prepare and the guarded commit. Test: test_replace_password_binds_to_session_captured_before_queueing.
- Rationale: Sol re-review 2026-11-25: capturing inside the worker let a session opened while the request was queued be written if it accepted the same key file.
