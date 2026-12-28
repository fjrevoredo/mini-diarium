---
name: pre-release
description: "Pre-release checklist for Mini Diarium. Run before tagging a release: verifies version consistency, archives completed TODOs, generates latest-changelog.md, optionally adds a release notification, and stamps the CHANGELOG date. Use when preparing a feature branch for merge and tagging."
compatibility: Designed for Claude Code. Requires git.
---

# Pre-Release Skill

Automates the pre-release preparation steps for Mini Diarium. Run this on the feature branch before tagging.

**Stop immediately on any guard failure** — do not continue to later steps.

## Autonomous mode

When the release runbook invokes this entry in autonomous mode, apply Step 5 mechanical fixes, but do not apply suggested user-facing rewrites. Include each suggestion in the report for the P4 review. In Step 7, add the notification without asking. Missing or invalid notification JSON is a STOP. If its release ID already exists, compare `version`, `summary`, `body`, `date`, and `linkUrl` with the entry that would be generated; continue only if all match, otherwise STOP and report the mismatches. Interactive mode retains the questions and edge cases below.

---

## Step 1 — CHANGELOG version check

Read `CHANGELOG.md`. Locate the first `## [X.Y.Z]` heading under `# Versions`.

- Extract `X.Y.Z` as `RELEASE_VERSION`.
- The heading must match `## [X.Y.Z] - Unreleased`. The marker is not bracket-wrapped, which matches the template at the top of `CHANGELOG.md` and every past release. A date in its place means the release is already stamped.
- If the heading already contains a date (e.g. `## [0.4.14] - 29-03-2026`) → **STOP** and tell the user the CHANGELOG appears already stamped for this release.

---

## Step 2 — Branch check

Run: `git rev-parse --abbrev-ref HEAD`

- The current branch must be `master` OR its name must contain `RELEASE_VERSION` as a substring.
  - Examples: branch `master` ✓; branch `release-v0.5.4` contains `0.5.4` ✓
- If not → **STOP** and ask the user to confirm they are on the correct branch.

---

## Step 3 — Version file consistency

Read all five files and verify each contains `RELEASE_VERSION`:

| File | What to check |
|------|---------------|
| `package.json` | `"version": "X.Y.Z"` field |
| `src-tauri/Cargo.toml` | first `version = "X.Y.Z"` under `[package]` |
| `src-tauri/tauri.conf.json` | `"version": "X.Y.Z"` field |
| `README.md` | badge string `version-X.Y.Z-blue` |
| `data/linux/io.github.fjrevoredo.mini-diarium.metainfo.xml` | first `<release version="X.Y.Z">` under `<releases>` |

- If **any** file has a different version → **STOP**, report every discrepancy, and suggest running `./bump-version.sh X.Y.Z` (Linux/macOS) or `.\bump-version.ps1 X.Y.Z` (Windows).
- All five must match before continuing.
- **Do not** add `crates/mini-diarium-core/Cargo.toml` to this table. The core crate's version (`0.1.0`) is **intentionally decoupled** from the app version — it is an internal path dependency, not bumped per release, and deliberately not wired into `bump-version.sh`/`.ps1`. See [`docs/OPEN_CORE_STRATEGY.md`](../../../../../docs/OPEN_CORE_STRATEGY.md).

---

## Step 3b — Lockfile integrity check

Verify that `package-lock.json` is healthy before the Flathub publish workflow runs against the tagged commit. A stale lockfile causes `ENOTCACHED` failures in vorarbeiter builds (the app works locally via `bun.lock`, but Flathub only reads the npm lockfile).

Run both checks:

**(a) Every `node_modules/` entry has `resolved` and `integrity` fields:**

```bash
node -e "const l=JSON.parse(require('fs').readFileSync('package-lock.json','utf8')); const m=Object.entries(l.packages||{}).filter(([k,v])=>k.startsWith('node_modules/')&&(!v.resolved||!v.integrity)); if(m.length){console.error('Stale lockfile — missing resolved/integrity:',m.map(([k])=>k).join(', '));process.exit(1)}else console.log('OK')"
```

**(b) No `package.json` dependency is absent from the lockfile:**

```bash
node -e "const p=JSON.parse(require('fs').readFileSync('package.json','utf8')); const l=JSON.parse(require('fs').readFileSync('package-lock.json','utf8')); const pkgs=l.packages||{}; const all=Object.assign({},p.dependencies||{},p.devDependencies||{},p.peerDependencies||{}); const missing=Object.keys(all).filter(d=>!pkgs['node_modules/'+d]); if(missing.length){console.error('Packages in package.json but not in lockfile:',missing.join(', '));process.exit(1)}else console.log('All deps accounted for')"
```

- If **either** check fails → **STOP** and tell the user: "`package-lock.json` is stale. Run `npm install --package-lock-only --ignore-scripts --legacy-peer-deps` to regenerate it, then re-run this step."
- If both pass → continue to Step 3c.

---

## Step 3c — Regenerate lockfile with npm

Regenerate `package-lock.json` using real npm (not bun) so the Flathub publish workflow generates correct vendored sources:

```bash
npm install --package-lock-only --ignore-scripts --legacy-peer-deps
```

- npm may say "up to date" but still modify the file if packages were added via bun since the last npm run.
- After running, re-run the Step 3b checks to confirm the lockfile is now healthy.
- If the lockfile was modified: note it in the completion report and include `package-lock.json` in the final `git add` command.
- **A modified lockfile always changes `npmDepsHash`**, even when the only change is the version string (the `0.7.4` → `0.7.5` bump). A stale hash makes `nix build .#default` fail in the Nix CI workflow on the release commit. Refresh it in `nix/package.nix` (the `frontend = buildNpmPackage { ... }` block) before tagging:
  - **Nix available:** run `nix run nixpkgs#prefetch-npm-deps -- package-lock.json` and paste the printed hash.
  - **Windows with WSL:** use [rootless Nix in WSL](../../../../../docs/NIX_WINDOWS_WSL.md) to compute it locally.
  - **No working local Nix:** add a "Nix hash refresh pending" item to the completion report. After an authorized push, copy the `got:` hash from the failing Nix CI run into `nix/package.nix`, push the follow-up, and confirm the Nix run is green **before tagging**.
  - Include `nix/package.nix` in the final `git add` command when it was changed.
- If the lockfile was not modified, `npmDepsHash` is unchanged: note "npmDepsHash: not needed" in the report.

---

## Step 4 — Archive completed TODO items

Read `docs/todo/TODO.md`. Find all top-level `- [x]` items **and** their indented sub-items (lines indented under a checked top-level item).

**If no checked items are found:** note this in the completion report and continue without modifying either file.

**If checked items are found:**

1. **Transform each checked item** for the archive:
   - Find lines of the form `- [x] **Title** — description`
   - Insert `(YYYY-MM-DD)` (today's ISO date, e.g. `(2026-03-29)`) between the closing `**` of the title and the ` — ` separator.
   - Result: `- [x] **Title** (2026-03-29) — description`
   - Indented sub-items are copied verbatim (no date inserted on sub-items).

2. **Prepend the block** to `docs/todo/TODO_ARCHIVE.md`:
   - Insert the archived items immediately after the `## Completed` heading line.
   - Add a single blank line between the new block and any pre-existing entries.
   - Do not add a blank line between the `## Completed` heading and the first new item.

3. **Remove the lines from `docs/todo/TODO.md`**:
   - Delete the checked items and their indented sub-items.
   - Do not introduce extra blank lines where they were removed (collapse consecutive blank lines to at most one).

4. **Move the detail sections**: move the `TODO-XXXX-YY` sections of the archived items from `docs/todo/TODO_EXTRA.md` to `docs/todo/TODO_EXTRA_ARCHIVE.md`, and update the links to them.

---

## Step 5 — Style and user-facing language review

**Scope:** only the `### Added`, `### Changed`, `### Fixed`, and `### Removed` sections of the current unreleased block in `CHANGELOG.md` — the same slice Step 6 reads to generate `latest-changelog.md`. `Internal` and `Security` sections are out of scope; they never reach `latest-changelog.md`.

1. Read [`docs/best-practices/WRITING_STYLE.md`](../../../../../docs/best-practices/WRITING_STYLE.md) and apply its rules to every entry in scope. Do not restate the rule list here — always read the current file, since duplicating it risks drifting out of sync.

2. **Mechanical style-guide violations** (em dashes used as connectors, prohibited filler phrases, emoji, 3+ consecutive sentences with identical grammatical structure, passive voice where active reads naturally, missing Oxford comma, semicolon misuse): fix directly in `CHANGELOG.md`. Preserve meaning and existing Markdown formatting (bold lead-in, sub-bullets, links, `(TODO-XXXX)`/issue references). List each fix in the completion report as `before → after` (a short form is fine for long entries).

3. **Internal/implementation-detail language** (internal file names, function/hook names, code-level mechanism names presented as the user-facing explanation, dev-only jargon) that isn't appropriate for an end user reading release notes: do **not** rewrite silently. Collect every instance with a suggested user-facing rewrite. In autonomous mode, report these without applying them; otherwise present them together via the question tool, batched (same pattern as Step 7's "ask user" question — not a hard STOP):
   - **Question:** "Apply N suggested rewrites for user-facing language?"
   - Frame each suggested rewrite as its own accept/skip item within that one question.
   - Apply only the rewrites the user accepts.
   - **Guidance, not a rule:** sub-bullets that are clearly a technical changelog record for developers (this repo's entries often nest an internal explanation under a user-facing headline bullet) are lower priority for rewriting than the top-level bullet text, since the top-level bullet is what a user reads first. Use judgment.

4. **No violations found:** note "no style/tone issues found" in the completion report and continue — don't fabricate a question prompt.

5. **Never a hard stop.** Once mechanical fixes are applied and any interactive suggestions answered, continue to Step 6 using the now-current `CHANGELOG.md` content. In autonomous mode include the unapplied suggestions in the report.

---

## Step 6 — Generate `latest-changelog.md`

1. Read `latest-changelog.template.md`. Extract the content between `<template>` and `</template>` tags (exclude the tags themselves and the HTML comment block above them).

2. Read `CHANGELOG.md`. Extract the unreleased section: everything after the `## [X.Y.Z] - Unreleased` heading line up to (but not including) the next `## [` heading.

3. Build `latest-changelog.md` at the repo root:

   - Start with `## What's Changed` heading.
   - On the next line: write 1–2 sentence synthesis of all the changes (no HTML comments — replace the `<!-- COMPACT SUMMARY -->` placeholder with real prose).
   - Then output sections in this fixed order: **Added → Changed → Fixed → Removed**.
   - `### Internal` and `### Security` are excluded on purpose. They stay in `CHANGELOG.md`, because the release workflow publishes `latest-changelog.md` as the public release body.
   - For each section:
     - Copy the heading (`### Added`, etc.) and all its entries verbatim from the CHANGELOG unreleased block.
     - **If a section is absent or has no entries in the CHANGELOG: omit the section heading entirely** — do not write an empty `### Section` heading.
   - The output must contain **no HTML comments** whatsoever.

4. Write the result to `latest-changelog.md` (overwrite if it already exists — no prompt needed).

---

## Step 7 — Add release notification (ask user)

Before stamping the CHANGELOG, in autonomous mode add the release notification as described below. Otherwise ask the user whether they want to add a release notification to `public/notifications.json`. Use the question tool:

- **Question:** "Add a release notification for vX.Y.Z to public/notifications.json?"
- **Options:**
  - "Yes, add notification" — proceed to add the entry
  - "No, skip" — skip to Step 8

**If the user chooses "Yes, add notification":**

1. Read `public/notifications.json` and parse it.
2. Read `latest-changelog.md` and extract the **compact summary** (the 1–2 sentence line immediately after the `## What's Changed` heading).
3. Build the new notification entry using the template in `assets/notification.template.json` (see the `<template>` block for the exact structure). Replace all placeholders:

```json
{
  "id": "vX.Y.Z-release",
  "type": "release",
  "version": "X.Y.Z",
  "title": "What's new in X.Y.Z",
  "summary": "<compact summary from latest-changelog.md>",
  "body": "<compact summary from latest-changelog.md>",
  "date": "YYYY-MM-DD",
  "linkUrl": "https://github.com/fjrevoredo/mini-diarium/releases/tag/vX.Y.Z",
  "linkLabel": "Full release notes"
}
```

- `summary` is required by the `NotificationEntry` type in `src/state/notifications.ts`. Set it even when it equals `body`.
- Use `X.Y.Z` (without the `v` prefix in the `version` field, but **with** the `v` prefix in `id` and `linkUrl`).
- `date` uses today's date in `YYYY-MM-DD` format.
- `body` should be the exact compact summary text (no quotes or extra wrapping).

4. **Prepend** the new entry to the `entries` array (newest first, matching the existing order).
5. Write the updated JSON back to `public/notifications.json` (use 2-space indentation, matching the existing format — a trailing newline at end of file is expected).

**If the user chooses "No, skip":** do nothing and proceed to Step 8.

**Edge cases:**
- If `public/notifications.json` is missing or cannot be parsed: in autonomous mode STOP; otherwise note the error and skip.
- If an entry with the same `id` already exists: in autonomous mode compare the fields specified above and STOP on mismatch; otherwise warn and skip. Never create a duplicate.

---

## Step 7b — Add release notes for Flathub

`bump-version` writes the `<release>` entry without notes, and Flathub asks for notes on each release. Do this step also when the notification is skipped.

1. In `data/linux/io.github.fjrevoredo.mini-diarium.metainfo.xml`, find the entry `<release version="X.Y.Z">`.
2. After its `<url type="details">` line, add the compact summary from `latest-changelog.md` as plain text, without Markdown. Escape `&`, `<`, and `>`:

```xml
      <description>
        <p>Compact summary.</p>
      </description>
```

3. If the entry already has a `<description>`, do not add a second one. If its text is different from the compact summary, replace the text.
4. If `appstreamcli` is available, run `appstreamcli validate --no-net` on the file. CI validates it too.

---

## Step 8 — Stamp CHANGELOG date

In `CHANGELOG.md`, replace the `Unreleased` token in the first version heading:

- Find: `## [X.Y.Z] - Unreleased`
- Replace with: `## [X.Y.Z] - DD-MM-YYYY` where `DD-MM-YYYY` is today's date in day-month-year format with leading zeros (e.g. `29-03-2026`).
- Only this one line changes — no other edits to CHANGELOG.md.

---

## Completion Report

After all steps complete, print a summary including:

- `RELEASE_VERSION` found and confirmed
- Which version files were checked (all five pass)
- Lockfile integrity check result (pass / regenerated / N/A)
- `npmDepsHash` status (refreshed / pending Nix CI hash / not needed because the lockfile did not change)
- Whether TODO items were archived (count, or "none found")
- Style/tone review: N mechanical fixes applied, N rewrites suggested (N accepted / N skipped), or "no issues found"
- Confirmation that `latest-changelog.md` was written
- Whether a release notification was added to `public/notifications.json` (or "user skipped" / "not added")
- Confirmation that the metainfo entry has release notes
- Confirmation that CHANGELOG was date-stamped

End the report with the exact `git add` command listing only the files that were actually modified:

```
git add CHANGELOG.md latest-changelog.md data/linux/io.github.fjrevoredo.mini-diarium.metainfo.xml <include package-lock.json only if regenerated by Step 3c> <include nix/package.nix only if npmDepsHash was refreshed> <include public/notifications.json only if a notification was added> <include docs/todo/TODO.md and docs/todo/TODO_ARCHIVE.md only if TODO items were archived>
```

Also remind the user to:
- Run `cargo audit` (requires `cargo-audit`) as a manual security check before tagging
- Review `latest-changelog.md` before pushing — it will be used by the release workflow
- Confirm the Nix workflow is green on the final release commit before tagging (needed after any lockfile change)

---

## Error Reference

| Situation | Behaviour |
|-----------|-----------|
| CHANGELOG top entry already has a date | STOP — ask user |
| Branch is not `master` and doesn't contain RELEASE_VERSION | STOP — ask user |
| Any version file mismatch | STOP — report all, suggest bump-version |
| No checked TODO items | Note it, continue |
| Style/tone review finds no issues | Note it, continue |
| `latest-changelog.md` already exists | Overwrite silently |
| Notification with same id already exists | Autonomous: compare fields, STOP on mismatch; interactive: warn and skip |
| `public/notifications.json` missing/unparseable | Autonomous: STOP; interactive: note error and skip |
| CHANGELOG section missing/empty | Omit that section heading from output |
| User skips release notification | Note it, continue |
| Lockfile integrity check fails (Step 3b) | STOP — tell user to run `npm install --package-lock-only --ignore-scripts --legacy-peer-deps` |
| Lockfile was regenerated (Step 3c) | Include `package-lock.json` in `git add`, refresh `npmDepsHash` in `nix/package.nix` |
| Lockfile changed and local Nix is unavailable | Report "Nix hash refresh pending"; after an authorized push, copy the `got:` hash from CI and confirm green on the corrected commit before tagging |

## Format Reference

| Field | Format | Example |
|-------|--------|---------|
| CHANGELOG date stamp | `dd-mm-YYYY` | `29-03-2026` |
| TODO archive date | `(YYYY-MM-DD)` | `(2026-03-29)` |
| Archive date position | between `**title**` and ` — ` | `**Title** (2026-03-29) — desc` |
| Notification date | `YYYY-MM-DD` | `2026-04-27` |
| latest-changelog.md | no HTML comments | all placeholders replaced with real content |
| Empty CHANGELOG section | omit heading entirely | no `### Fixed` if no Fixed entries |
