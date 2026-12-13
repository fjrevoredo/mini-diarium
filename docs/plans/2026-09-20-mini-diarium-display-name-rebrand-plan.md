# Mini Diarium Display-Name Rebrand

## Metadata

- Plan Status: IN PROGRESS
- Plan Format: manual-planning v2.0.0
- Template: milestoned
- Tracking: untracked (locally excluded)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-11-16 22:04 UTC
- State: MS Store: 0.8.0 (Submission 11, Fenmark package) published 2026-11-16. Listing-only Submission 12 (product name Fenmark, description from longDescription) submitted for certification 2026-11-16; Task 5.1 validation waits on it. Flathub #28 and winget-pkgs #469106 merged.
- Green / Red: No code change since the 0.8.0 release; docs-only commit 391e288 (Store gotchas in RELEASING.md).
- Next runnable: 4.6,5.4,7.3
- Live environment: Domain check script: docs/plans/2026-09-20-mini-diarium-display-name-rebrand-check-domains.sh (untracked, bash, expect 6/6). Partner Center actions need the user's explicit yes per click.
- Next IDs: Task 7.6; DEC-005
- Risks: CI msstore publish deletes pending drafts: Submission 12 must publish before the 0.8.1 release dispatches the Store workflow. Store poster art (9:16) and screenshots still show Mini Diarium. Cloudflare www rules on mini-diarium.com are disabled, not deleted.
- Stop: ask — Follow-ups, in order: (1) After Submission 12 publishes: confirm apps.microsoft.com/detail/9PJFTX44ZS43 shows Fenmark; then 7.3 CHANGELOG line. Optional (ask): set Fenmark as dashboard name; new poster art. KEEP the 'Mini Diarium' reserved name (user decision 2026-11-16: blocks reuse by others). (2) 4.6 email Timo. (3) 5.4 SourceForge title/description. (4) X handle decision. (5) Optional: soft-404 TODO, MSI/deb/DMG upgrade VM checks. (6) 7.4 cleanup, 7.5 final verification. Milestone 6 (6.1, TODO-0156) 4-8 weeks after 2026-11-02.

## Context For A Clean Session

Timo Partl (developer of Diarium, diariumapp.com) emailed on 2026-09-08 asking Mini Diarium to
drop "Diarium" from its name to avoid buyer confusion (both apps ship on Windows/macOS in the
same category). Both parties agreed by email the same day to a **display-name-only rename**
("Option A"): change every user-visible name, keep every internal/technical identifier as-is.
Full background, file inventory, and the email log live in
`docs/explorations/2026-09-08-rebranding-audit.md` — read it before touching any task below if
anything here seems underspecified.

This plan's shape (staging, scope boundaries, transition messaging) was settled in a
`runbooks grilling` session on 2026-09-20. That session's decisions are baked into the milestones
below; they are not re-litigated here.

**The new display name is `Fenmark` and the new domain is `fenmark.app`.** The plan was written
with the placeholder tokens `<NEW_NAME>` and `<NEW_DOMAIN>`; Task 1.1 replaced them across this
file on 2026-11-01 (see the Decision Log).

- Repository: `D:\Repos\mini-diarium`, branch `master`, clean at `68dcda9` when written;
  **revalidated 2026-10-12 at `e1e5790` (v0.7.5)**. The revalidation refreshed every line
  reference below, found that the six translated locales are `.json` files, and added the
  installer upgrade-code risk, Rust strings, Linux metadata, in-app domain links, the
  default journal folder, and the already-live website banner. Details: the
  "Revalidation (2026-10-12)" section of `docs/explorations/2026-09-08-rebranding-audit.md`.
- Stack: SolidJS + TypeScript (frontend), Rust/Tauri v2 (backend, three-crate Cargo workspace),
  static HTML/CSS/JS website. Windows execution note: route project commands through
  `cmd.exe /c ...` from this shell (see root `CLAUDE.md` → Execution Environment); `cargo` runs
  bare.
- Exact commands:
  - Type-check: `cmd.exe /c bun run type-check`
  - Lint: `cmd.exe /c bun run lint`
  - Frontend tests: `cmd.exe /c bun run test:run`
  - Backend tests: `cargo test --workspace`
  - Build: `cmd.exe /c bun run build`
  - Locale validation: `cmd.exe /c bun run validate:locales`
  - Website static build (side-effecting, use PowerShell tool directly, not Bash+cmd.exe):
    `bun run website:build-static`
  - Blog post generation: `cmd.exe /c bun run website:blog`
  - Coverage patch gate: `cmd.exe /c bun run coverage:diff`

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Rename boundary (Option A) confirmed by both parties | Keep `com.minidiarium`, MSIX `Identity/@Name`, Flatpak reverse-DNS ID, WinGet `PackageIdentifier`, GitHub repo slug, Homebrew tap/cask token, SourceForge slug. Change everything a user reads. | `docs/explorations/2026-09-08-rebranding-audit.md` Email Log, message 3 |
| Tauri identifier (untouched) | `com.minidiarium` | `src-tauri/tauri.conf.json:5` |
| Tauri product name (in scope) | `"productName": "Mini Diarium"` | `src-tauri/tauri.conf.json:3` |
| MSIX Identity Name (untouched) | `fjrevoredo.MiniDiarium` | `msix/Package.appxmanifest` `<Identity ...>` around line 27 |
| MSIX DisplayName (in scope) | `Mini Diarium` at two locations | `msix/Package.appxmanifest:34` (`Properties/DisplayName`), `:51` (visual element `DisplayName`) |
| WinGet PackageIdentifier (untouched) | `fjrevoredo.MiniDiarium` | `.github/workflows/winget-publish.yml:16` |
| WinGet PackageName source | **Probably carried over from the previous manifest, not derived from the installer.** The workflow passes only version, URLs, release date and notes; the winget-create `update` docs describe updating "the new URL, hash and version" only | `.github/workflows/winget-publish.yml:109-114` (revalidated 2026-10-12; the 2026-09-20 claim cited the download step at `:88-95`) |
| MSI upgrade code (in scope, must be pinned) | Not set in `tauri.conf.json`; Tauri defaults it to UUID v5 of `<productName>.exe.app.x64`, so a `productName` change makes a separate MSI product | `tauri-utils-2.9.3/src/config.rs:746-753` (installed source, 2026-10-12) |
| NSIS install mode | `perMachine`; install folder/uninstall key likely keyed on product name (not verified in source) | `src-tauri/tauri.conf.json` `bundle.windows.nsis` |
| Release asset names (untouched) | Fixed `Mini-Diarium-${VERSION}-*` names, independent of `productName` | `.github/workflows/release.yml:170-199`, `winget-publish.yml:50`, `homebrew-cask.yml:35` |
| Default new-journal folder | `Documents/Mini Diarium` (pre-fill only; existing journals stored by absolute path) | `crates/mini-diarium-core/src/config.rs:167` |
| Rust user-visible strings | Window title `lib.rs:266`, macOS menu `menu.rs:34`, export headers `export/html.rs:51`, `export/markdown/mod.rs:89`, `export/json.rs:67`, backup error `backup/inspect.rs:114`; tests assert some of them (`export/json.rs:127`, `export/markdown/mod.rs:200,208`) | grep, 2026-10-12 |
| Linux/bundle metadata | `data/linux/io.github.fjrevoredo.mini-diarium.desktop` (`Name=`, `StartupWMClass=`), `.metainfo.xml` (`<name>`, description, homepage), `tauri.conf.json` `longDescription`, `nix/package.nix:168` `homepage` | grep, 2026-10-12 |
| Website rename banner already live | `website/index.html:216-239` (commit `87afa29`, 2026-09-15), copy says "the new name has not been decided yet"; dismiss key `rebrand-banner-dismissed`; handler in `website/js/main.js` | grep, 2026-10-12 |
| Homebrew tap (untouched) | `fjrevoredo/homebrew-mini-diarium` | `.github/workflows/homebrew-cask.yml:59-60` |
| Flatpak app ID (untouched) | `io.github.fjrevoredo.mini-diarium` | `flatpak/io.github.fjrevoredo.mini-diarium.yml:1` |
| SourceForge slug (untouched) | `mini-diarium` | `website/index.html:351` (`sourceforge.net/projects/mini-diarium/...`) |
| Tauri `mainBinaryName` / Cargo package name (untouched) | Not set / `mini-diarium` — binary stays `mini-diarium.exe`, which `scripts/build-msix.ps1:83` depends on | `src-tauri/Cargo.toml:2`, `scripts/build-msix.ps1:83` |
| GitHub repo slug (untouched) | `fjrevoredo/mini-diarium` | `git remote -v` |
| npm/Cargo/nix internal names (untouched, cosmetic only) | `package.json:2`, workspace crates, `nix/package.nix:57,85` | grep, no public registry publication found |
| CHANGELOG exists | `CHANGELOG.md` at repo root | `ls CHANGELOG.md` |
| In-app English strings needing the new name | 20 hits in `src/i18n/locales/en.ts`, including `appName` (`:760`), onboarding welcome (`:192`, `:913`), share message with embedded old domain (`:827`), Support overlay copy (`:769-818`), spell-check/font warnings (`:414-467`), website-docs line (`:924`), Flatpak folder warning (`:964`) | grep, 2026-10-12 |
| Hardcoded (non-locale) component strings | `src/components/layout/Sidebar.tsx:99` (`<h2>`), `alt="Mini Diarium"` in `JournalPicker.tsx:247`, `PasswordCreation.tsx:69`, `PasswordPrompt.tsx:181`, `AboutOverlay.tsx:58`; feedback subject `src/lib/feedback-links.ts:15` | grep, 2026-10-12 |
| Hardcoded in-app links to the old domain | `AboutOverlay.tsx:87`, `OnboardingOverlay.tsx:150`, `preferences/PreferencesAdvancedTab.tsx:134`, `preferences/PreferencesWritingTab.tsx:12`, `ProjectSupportOverlay.tsx:19-20` | grep, 2026-10-12 |
| Translated locales needing the same edits | `pt-BR.json`, `it.json`, `hi.json`, `fr.json`, `es.json`, `de.json` under `src/i18n/locales/` (18-19 hits each) | grep, 2026-10-12 |
| Logo has no baked-in text | `public/logo-transparent.svg` visually confirmed clean | Audit, 2026-09-08 (resolved item, no re-check needed) |

### Hard constraints

1. **Never touch Tier 3 identity fields** (`tauri.conf.json:5` `identifier`, MSIX
   `Identity/@Name`, Flatpak app ID, WinGet `PACKAGE_IDENTIFIER`) — changing any of these makes
   Tauri resolve a different `app_data_dir`, which orphans every existing installed user's
   encrypted journal (see `docs/explorations/2026-09-08-rebranding-audit.md` Tier 3 findings).
   This plan's entire point is to avoid that risk; violating this constraint reintroduces it.
2. **Never rename the GitHub repo slug, Homebrew tap/cask token, or SourceForge project slug** —
   settled explicitly in the 2026-09-20 grilling session as "leave as legacy identifiers," to
   avoid unforced CI re-linking risk (SonarCloud/Codecov) and breaking existing user-typed
   install commands, for a cosmetic-only benefit.
3. **Never rewrite historical blog posts** — settled in the same session; editing already-indexed
   posts risks looking revisionist and disturbs existing SEO. The rename is communicated via one
   new announcement post instead (Milestone 4).
4. **Milestone 3 (in-app) and Milestone 5 (store listings) are not required to ship together** —
   Milestone 5's sub-tasks depend on external review processes (Partner Center, `winget-pkgs`,
   Homebrew tap PR, SourceForge project settings) with no controllable timeline. Do not block
   Milestone 3/4 release on Milestone 5 completion.

## Goal

Every user-visible surface (in-app UI across all 7 locales, website, README/root docs, and store
listing display names) shows `Fenmark` instead of "Mini Diarium," while every internal
identifier, package slug, and repo/tap/project slug stays byte-for-byte unchanged — so no existing
user's encrypted journal data is at risk and no external distribution channel breaks.

## Scope

- `src/i18n/locales/en.ts` and the six translated locale files: `appName`, onboarding/welcome
  strings, the pre-written share message (including its embedded domain), and any other
  user-visible "Mini Diarium" string found by the Milestone 3 sweep.
- Hardcoded (non-locale-driven) component strings: `Sidebar.tsx`, `JournalPicker.tsx`,
  `PasswordCreation.tsx`, `PasswordPrompt.tsx`, `AboutOverlay.tsx`.
- Hardcoded in-app links to `mini-diarium.com` (About, Onboarding, Preferences, Support overlay).
- `src-tauri/tauri.conf.json` `productName` and `longDescription` (not `identifier`), plus a
  pinned `bundle.windows.wix.upgradeCode` so the MSI keeps upgrading in place.
- Rust user-visible strings: window title, macOS app menu, export headers/metadata, backup
  error message, and (per Open Question 2) the default new-journal folder name.
- Linux desktop/AppStream metadata (`data/linux/`) and `nix/package.nix` `homepage`.
- Website marketing chrome, current `website/docs-src/` pages, the hand-written pages
  (`compare/`, `encrypted-journal/`, `privacy/`, `donate/`, `newsletter/`), `nginx.conf`,
  the existing rename banner, and one new announcement blog post.
- New domain registration and a permanent redirect from `mini-diarium.com`.
- Store listing **display** fields only: MSIX `DisplayName` (both locations), WinGet
  `PackageName` (auto-derived), Homebrew cask description text, SourceForge project title/
  description.
- README.md and root-level docs (`CLAUDE.md`, `PHILOSOPHY.md`, `SECURITY.md`, `DONATE.md`,
  `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`).
- A transition-period "formerly Mini Diarium" note, shown in-app and on the website only, for
  roughly one release cycle (4-8 weeks) after Milestone 3/4 ship.
- A `docs/todo/TODO.md` entry tracking this effort, via the `todo-manager` skill.

## Non-Goals

- Any Tier 3 identity change: `com.minidiarium`, MSIX `Identity/@Name`, Flatpak app ID, WinGet
  `PACKAGE_IDENTIFIER` — and therefore no `app_data_dir` migration code.
- GitHub repo rename, Homebrew tap/cask token rename, binary rename, WinGet identifier move,
  Flatpak app ID rename. These go to a separate follow-up plan (Task 7.1 step 3). SourceForge
  slug rename is never done.
- Rewriting historical blog posts.
- Choosing the actual new name or domain, or clearing its trademark/availability — that decision
  happens before Task 1.1 runs; this plan only mechanically propagates the result.
- A sweep of the ~390 internal-only files (`docs/`, `.claude/`, `.agents/`, `crates/`, `scripts/`,
  code comments) that mention "Mini Diarium" but are never seen by a user — tracked as a separate,
  lower-priority follow-up TODO (Task 7.1), not part of this plan's completion criteria.

## Assumptions

- The new display name and domain are finalized by the time Task 1.1 runs (external process —
  name brainstorm plus domain/trademark check — outside this plan's mechanics).
- No auto-updater exists (`PHILOSOPHY.md` — "no update checks"), so the rename reaches existing
  installs passively, only as users update on their own schedule; this is expected and does not
  need mitigation.
- `wingetcreate update` (Task 5.2) most likely does **not** change `PackageName`: it updates
  URL, hash, version and the fields passed as flags (`.github/workflows/winget-publish.yml:109-114`).
  Task 5.2 therefore plans for a manual `PackageName` edit, and only skips it if the first
  post-rename manifest proves otherwise. (Revised 2026-10-12; the 2026-09-20 version assumed
  auto-derivation.)
- The formal trademark search on "Fenmark" is clear before Task 1.1 runs. Done 2026-10-12:
  USPTO and TMview (EU/UK/international) show no conflicting mark (shortlist Rounds 6-7).

## Open Questions

- **Support contact email** (surfaced during this plan's self-check, 2026-09-20 — not covered by
  the original audit or the grilling session): the website footer has `mailto:minidiarium@gmail.com`
  with `aria-label="Email Mini Diarium"` (`website/index.html:967`). Resolved: **keep the
  existing address**, update only the visible link text/`aria-label` to reference `Fenmark` —
  no mailbox migration. Folded into Task 4.1.
- **Open Question 2 — default new-journal folder** (surfaced in the 2026-10-12 revalidation):
  `crates/mini-diarium-core/src/config.rs:167` pre-fills `Documents/Mini Diarium` for new
  journals. Renaming it to `Documents/Fenmark` affects only journals created after the
  release (existing ones are stored by absolute path), but users with both old and new
  journals then have two sibling folders. Options: (a) rename it, (b) keep it as a legacy
  name like the other identifiers, (c) rename it but keep using `Documents/Mini Diarium` when
  that folder already exists. **Resolved 2026-10-12: (c).** Option (a) alone would create an
  empty `Documents/Fenmark` folder for existing users, because the default folder is
  created as soon as the create dialog asks for it
  (`src-tauri/src/commands/auth/auth_journals.rs:273-275`). The legacy fallback is temporary
  and is removed later (Task 7.1 files the follow-up).
- **Open Question 3 — the existing website banner** (surfaced 2026-10-12): a "We're renaming
  Mini Diarium" banner has been live since 2026-09-15 (`website/index.html:216-239`).
  Task 4.2 now reuses it instead of adding a second one. **Resolved 2026-10-12: keep the
  current copy unchanged until Stage 1 (at least a minimal version) ships**; Task 4.2 updates
  it in that release, not earlier.

Everything else — scope, staging, and every boundary decision — was resolved in the 2026-09-20
`runbooks grilling` session (see Context For A Clean Session) and confirmed by the user.

## Milestones

### Milestone 1: Lock The Name And Prepare This Plan

- Status: COMPLETED
- Purpose: Turn this plan from a template into an executable, name-specific document, and make
  the effort visible in the project's normal TODO tracking.
- Exit Criteria: This file contains no `<NEW_NAME>` or `<NEW_DOMAIN>` placeholder tokens, and a
  TODO entry exists tracking the rebrand.

#### Task 1.1: Substitute The Name/Domain Placeholders Across This Plan

- Status: COMPLETED
- Depends On: none
- Objective: Every `<NEW_NAME>` and `<NEW_DOMAIN>` token in this plan file is replaced with the
  finalized display name and domain.
- Reference: The name/domain decision, the full candidate shortlist, collision/domain due
  diligence, and the rejected-candidates list all live in
  `docs/explorations/2026-09-20-rebrand-name-shortlist.md` — read that document first if any
  context below seems underspecified. Decision (2026-09-20): name is **Fenmark**, domain is
  **`fenmark.app`** (already purchased).
- Steps:
  1. Confirm the finalized display name and domain externally (this plan does not perform that
     selection — see Non-Goals). This includes a clear formal trademark search (USPTO/EUIPO)
     on the name — done 2026-10-12 (USPTO + TMview clear); see the shortlist's Rounds 6-7.
  2. Run a find-and-replace across this file only:
     `sed -i 's/<NEW_NAME>/ActualName/g; s/<NEW_DOMAIN>/actualdomain.com/g' docs/plans/2026-09-20-mini-diarium-display-name-rebrand-plan.md`
     (substitute the real name/domain for `ActualName`/`actualdomain.com`).
  3. Re-read the file to confirm every occurrence reads naturally (e.g. no broken possessives or
     capitalization introduced by the substitution).
- Validation: `grep -n '<NEW_NAME>\|<NEW_DOMAIN>' docs/plans/2026-09-20-mini-diarium-display-name-rebrand-plan.md`
  matches only lines that describe the substitution itself (Context, Milestone 1, the Decision
  Log), never a step of Milestone 2 onward. Done 2026-11-01.
- Notes: This task edits only the plan file, never application code. No task in Milestone 2
  onward may start before this task is COMPLETED.

#### Task 1.2: Register The Rebrand In TODO Tracking

- Status: COMPLETED
- Depends On: 1.1
- Objective: The rebrand has a tracked entry in `docs/todo/TODO.md` with an auto-assigned ID,
  per root `CLAUDE.md` Agent Workflow Rule #4.
- Steps:
  1. Load the `todo-manager` skill and add an entry describing the display-name rebrand,
     referencing this plan file's path.
- Validation: The new TODO entry is visible in `docs/todo/TODO.md` with a valid ID. Done
  2026-11-01: `TODO-0155` (High Priority).
- Notes: None.

### Milestone 2: Register The New Domain

- Status: COMPLETED
- Purpose: Secure `fenmark.app` immediately once the name is final, decoupled from how fast the
  rest of the rollout ships, to avoid squatting risk once the name becomes discoverable (e.g. via
  this plan, a public issue, or a PR).
- Exit Criteria: `fenmark.app` is registered under the project's control.

#### Task 2.1: Register `fenmark.app`

- Status: COMPLETED
- Depends On: 1.1
- Objective: `fenmark.app` is registered and resolvable, even if only to a minimal holding page
  until Milestone 4 lands.
- Steps:
  1. Register `fenmark.app` with the project's existing registrar/DNS provider.
  2. Point it at a minimal holding page or leave it unresolvable until Task 4.3 wires the real
     redirect — either is acceptable; the registration itself is what matters for this task.
- Validation: A WHOIS/registrar lookup for `fenmark.app` shows it registered under the project's
  control.
- Notes: Independent of Milestone 3; do not wait for Milestone 3 to start this. The registration
  itself is already done: `fenmark.app` was registered at Namecheap on 2026-09-20, expiring
  2028-09-20 (RDAP check, 2026-10-12). Mark this task COMPLETED as soon as the plan is
  approved and Task 1.1 is done; only the validation lookup remains.

### Milestone 3: Stage 1 — In-App UI Rename (All Locales Together)

- Status: COMPLETED
- Purpose: Ship the in-app rename as one release, with every locale updated together (per the
  grilling session's "all locales together, not phased" decision), plus the transition-period
  "formerly Mini Diarium" note.
- Exit Criteria: `bun run type-check`, `bun run test:run`, and `bun run validate:locales` all
  pass; a manual pass through onboarding, the About screen, and the journal picker shows
  `Fenmark` with no leftover "Mini Diarium" text; a native build's title bar/Start Menu entry
  shows `Fenmark`; installing the new MSI and NSIS builds over an existing v0.7.x install
  upgrades in place (one entry in Installed Apps, existing journals still open).

#### Task 3.1: Update English Locale Strings

- Status: COMPLETED
- Depends On: 1.1
- Objective: `src/i18n/locales/en.ts` shows `Fenmark` everywhere "Mini Diarium" appeared, and
  the pre-written share message points at `fenmark.app`.
- Steps:
  1. Edit `appName: 'Mini Diarium'` at `en.ts:760` → `Fenmark`.
  2. Edit the two `'Welcome to Mini Diarium'` strings at `en.ts:192` and `en.ts:913`.
  3. Edit the share message at `en.ts:827`, replacing both "Mini Diarium" and
     `https://mini-diarium.com/` with `Fenmark` and `https://fenmark.app/`.
  4. Edit the remaining hits (20 in total on 2026-10-12): the three other `title:` values
     (`:56`, `:124`, `:159`), spell-check and font warnings (`:414`, `:416`, `:467`), the
     Support overlay block (`:769-818`), the website-docs line (`:924`), and the Flatpak folder
     warning (`:964`). Re-grep first; line numbers drift.
- Validation: `grep -inE "mini[- ]?diarium" src/i18n/locales/en.ts` exits 1 with no output (using
  the audit's own canonical pattern — a literal-dot `mini.diarium` pattern would miss
  "MiniDiarium" with no separator).
- Notes: Do not touch anything outside string values (keys, code structure).

#### Task 3.2: Update Hardcoded Component Strings

- Status: COMPLETED
- Depends On: 1.1
- Objective: Every hardcoded (non-locale) "Mini Diarium" reference in components reads
  `Fenmark`.
- Steps:
  1. `Sidebar.tsx:99` — `<h2>Mini Diarium</h2>` → `<h2>Fenmark</h2>`.
  2. `alt="Mini Diarium"` in `JournalPicker.tsx:247`, `PasswordCreation.tsx:69`,
     `PasswordPrompt.tsx:181`, `AboutOverlay.tsx:58` → `alt="Fenmark"`.
  3. Feedback e-mail subject in `src/lib/feedback-links.ts:15` → `Fenmark feedback`.
  4. Replace `https://mini-diarium.com` with `https://fenmark.app` in the hardcoded links:
     `AboutOverlay.tsx:87`, `OnboardingOverlay.tsx:150`,
     `preferences/PreferencesAdvancedTab.tsx:134`, `preferences/PreferencesWritingTab.tsx:12`,
     `ProjectSupportOverlay.tsx:19-20`. Leave `github.com/fjrevoredo/mini-diarium` links and
     internal ids (`mini-diarium-print-layer`, `[mini-diarium]` log prefixes, default export
     filenames) alone — they are Task 7.1's job.
- Validation: `grep -rn "Mini Diarium\|mini-diarium\.com" src/components/ src/lib/` returns
  only comments (for example `AboutOverlay.tsx:97`) and test files.
- Notes: Prefer pulling these from the `appName` locale key instead of a second hardcoded literal
  if a component already imports the i18n context — reduces future rename surface, but is not
  required for this task to pass.

#### Task 3.3: Update Tauri `productName`

- Status: COMPLETED
- Depends On: 1.1
- Objective: `src-tauri/tauri.conf.json` `productName` is `Fenmark`; `identifier` is
  byte-for-byte unchanged; the MSI and NSIS installers still upgrade an existing install in
  place instead of installing a second copy.
- Steps:
  1. **Before** changing `productName`, run `cmd.exe /c bun run tauri inspect wix-upgrade-code`
     and pin the printed GUID as `bundle.windows.wix.upgradeCode` in `tauri.conf.json`
     (installed `tauri-utils-2.9.3/src/config.rs:746-753`: the default is derived from
     `productName`). Commit this on its own, before the rename.
  2. NSIS: add an uninstall-old-version hook. Confirmed 2026-10-13 in the bundler source for
     `@tauri-apps/cli-v2.11.5` (`crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi`):
     the uninstall key is `…\Uninstall\${PRODUCTNAME}` (`:66`) and the per-user install folder
     is `$LOCALAPPDATA\${PRODUCTNAME}` (`:514`). Without a hook, the new installer does not see
     the "Mini Diarium" install and users get two copies. Add an `NSIS_HOOK_PREINSTALL` macro
     (`bundle.windows.nsis.installerHooks`) that reads `UninstallString` from the
     `Uninstall\Mini Diarium` key (HKCU and HKLM) and runs it silently. The old uninstaller
     deletes `$APPDATA\com.minidiarium` only when its "delete app data" checkbox is set
     (`installer.nsi:864-883`), so a silent run keeps the user data. Re-check the template
     line numbers against the CLI version installed at execution time (Agent Workflow Rule #5).
  3. Linux .deb/.rpm: add package replacement fields. Confirmed in the same bundler version:
     the package name is `kebab(productName)` (`linux/debian.rs:172`, `linux/rpm.rs:62`), so
     it becomes `fenmark` while the binary stays `/usr/bin/mini-diarium`, and `dpkg` refuses
     the file conflict. Set `bundle.linux.deb.conflicts` and `bundle.linux.deb.replaces` to
     `["mini-diarium"]`, and `bundle.linux.rpm.conflicts` and `bundle.linux.rpm.obsoletes` to
     `["mini-diarium"]` (supported at `debian.rs:233-242`, `rpm.rs:118-137`).
  4. Edit `src-tauri/tauri.conf.json:3` — `"productName": "Mini Diarium"` → `"productName": "Fenmark"`,
     and rewrite `longDescription` to use `Fenmark`.
  5. Confirm `src-tauri/tauri.conf.json:5` `"identifier": "com.minidiarium"` is untouched, and
     that `mainBinaryName` stays unset (`scripts/build-msix.ps1:83` expects `mini-diarium.exe`).
     The binary rename belongs to the follow-up identifier plan (Task 7.1).
- Validation: `grep -n "identifier" src-tauri/tauri.conf.json` still shows `com.minidiarium`;
  `cmd.exe /c bun run build` succeeds; on a Windows VM with v0.7.5 installed, the new MSI and
  NSIS installers each leave a single `Fenmark` entry in Installed Apps and the existing
  journal still opens, the old install folder is gone, and app data is intact; on Ubuntu with
  the v0.7.5 `.deb` installed, `apt install ./fenmark.deb` replaces `mini-diarium` in one step
  (same check with `dnf` and the `.rpm` on Fedora); on macOS, record what happens to
  `/Applications/Mini Diarium.app`.
- Notes: The macOS bundle becomes `Fenmark.app` next to `Mini Diarium.app` (same bundle ID)
  for DMG users; Task 4.4 and Task 7.2 tell them to delete the old bundle. Task 5.3 updates the
  cask's `app` stanza to match. Release asset names do not change (`release.yml:170-199`
  renames them). Source: `docs/explorations/2026-10-13-rebrand-identifiers-round-2.md`.

#### Task 3.4: Add In-App Transition Messaging

- Status: COMPLETED
- Depends On: 3.1, 3.2
- Objective: The About screen (or onboarding welcome screen) shows a subtitle/note such as
  "(formerly Mini Diarium)" for the transition window.
- Steps:
  1. Add a new i18n key (e.g. `formerlyMiniDiarium`) to `en.ts` with copy like
     "(formerly Mini Diarium)".
  2. Render it in `AboutOverlay.tsx` near the existing `alt="Fenmark"` logo, or on the
     onboarding welcome screen near `en.ts:189`/`:868` — pick one consistent location.
- Validation: Manual UI check: the transition note is visible in the chosen location after a dev
  build.
- Notes: This is new content, not a rename of existing content — keep it small and removable,
  since Milestone 6 deletes it later.

#### Task 3.5: Re-Translate The Same Strings Across All Six Locales

- Status: COMPLETED
- Depends On: 3.1, 3.4
- Objective: `pt-BR.json`, `it.json`, `hi.json`, `fr.json`, `es.json`, `de.json` carry the same rename (including
  the new transition-note key) as `en.ts`, translated per-language — not a literal string swap,
  since word order/articles/gendered phrasing around the product name differ per language.
- Steps:
  1. For each of the six `.json` locale files under `src/i18n/locales/`, update the same keys
     touched in Task 3.1 and 3.4, translating the surrounding sentence, not just the name token.
  2. Run `cmd.exe /c bun run validate:locales` after each locale to catch structural drift early.
- Validation: `cmd.exe /c bun run validate:locales` passes for all locales;
  `grep -ciE "mini[- ]?diarium" src/i18n/locales/*.json` shows 0 for every file except hits
  inside the transition-note key from Task 3.4.
- Notes: Ships in the same release as Task 3.1-3.4, per the grilling session's "all locales
  together" decision — do not defer any locale to a later release.

#### Task 3.6: Sweep For Any Remaining In-App Occurrence

- Status: COMPLETED
- Depends On: 3.1, 3.2, 3.5
- Objective: No user-visible "Mini Diarium" string remains anywhere under `src/`.
- Steps:
  1. `grep -rniE "mini[- ]?diarium" src/ --include="*.tsx" --include="*.ts" --include="*.json" -l | grep -v test`
     and manually inspect each hit for whether it's user-visible (UI string) vs. internal
     (comment, test fixture, type name) — only fix user-visible hits here; internal ones are
     Task 7.1's job.
- Validation: Manual review confirms zero remaining user-visible hits; internal-only hits are
  left for Task 7.1 and are not a failure of this task.
- Notes: None.

#### Task 3.7: Update Rust User-Visible Strings

- Status: COMPLETED
- Depends On: 1.1
- Objective: Every string the Rust side shows to a user, or writes into a user's export, reads
  `Fenmark`.
- Steps:
  1. Window title `src-tauri/src/lib.rs:266` and macOS app menu `src-tauri/src/menu.rs:34`.
  2. Export headers: `crates/mini-diarium-core/src/export/html.rs:51`,
     `export/markdown/mod.rs:89`, and `export/json.rs:67` (`metadata.application`). Update the
     tests that assert these (`export/json.rs:127`, `export/markdown/mod.rs:200,208`).
  3. Backup error `crates/mini-diarium-core/src/backup/inspect.rs:114`.
  4. Default new-journal folder (Open Question 2, option c):
     `crates/mini-diarium-core/src/config.rs:167` returns `Documents/Fenmark`, unless
     `Documents/Mini Diarium` already exists as a directory, in which case it returns that
     legacy folder. Keep `default_journal_dir` pure if possible (for example, pass the
     existence check in, as `documents_dir` is passed in today). Update the test at
     `src-tauri/src/commands/auth/auth_journals.rs:564` and add tests for both branches
     (legacy folder present / absent). Mark the legacy branch with a comment that names the
     removal follow-up.
  5. Leave `import/minidiary.rs` messages and fixtures alone: they describe the old export
     format, and the importer does not check `metadata.application`.
- Validation: `cargo test --workspace` passes; a JSON, Markdown and HTML export from a dev
  build shows `Fenmark` in its header/metadata; an old JSON export still imports; with
  `Documents/Mini Diarium` present the create dialog pre-fills it and no
  `Documents/Fenmark` folder appears, and without it the dialog pre-fills
  `Documents/Fenmark`.
- Notes: Check `crates/mini-diarium-core/API.md` if any changed string is part of the
  documented contract.

#### Task 3.8: Update Linux And Package Metadata

- Status: COMPLETED
- Depends On: 1.1
- Objective: Linux launchers, AppStream/Flathub metadata and the Nix package show `Fenmark`
  and `fenmark.app`; the Flatpak app ID and file names stay unchanged.
- Steps:
  1. `data/linux/io.github.fjrevoredo.mini-diarium.desktop`: `Name=` → `Fenmark`. Check what
     `StartupWMClass=` must match after the `productName` change (window class on X11) and
     set it from a real Linux build, not by guess.
  2. `data/linux/io.github.fjrevoredo.mini-diarium.metainfo.xml`: `<name>`, the description
     prose, and `<url type="homepage">` → `https://fenmark.app`. Keep `<id>` and the
     `launchable` file name.
  3. `nix/package.nix:168` `homepage` → `https://fenmark.app`.
- Validation: `appstreamcli validate` (or the Flathub linter) passes on the metainfo file; the
  launcher shows `Fenmark` and the dock groups the running window under it.
- Notes: The Flathub listing reads this metainfo on the next Flathub release — no separate store
  form.

### Milestone 4: Stage 1 — Website Rename And Announcement (Ships Alongside Milestone 3)

- Status: IN PROGRESS
- Purpose: Update all user-visible website copy, wire the domain redirect, and announce the
  rename via a new blog post — without touching the historical archive.
- Exit Criteria: `website:build-static` runs clean with no unexpected diffs beyond the rename;
  `mini-diarium.com` 301-redirects to `fenmark.app`; the announcement post is live; Timo has
  been told (Task 4.6).

#### Task 4.1: Update Website Marketing Chrome (Copy, SEO Tags, And Structured Data)

- Status: COMPLETED
- Depends On: 1.1, 2.1
- Objective: `website/index.html` and current `website/docs-src/` pages show `Fenmark` in all
  user-visible copy, and every hardcoded `mini-diarium.com` reference in `website/index.html`'s
  `<head>`/JSON-LD/footer now points at `fenmark.app`. The SourceForge link's visible label may
  change but its URL (`sourceforge.net/projects/mini-diarium/...`, `website/index.html:351`)
  stays unchanged.
- Steps:
  1. Edit `website/docs-src/*.md` pages containing "Mini Diarium" (never hand-edit generated
     `website/docs/` output — see root `CLAUDE.md` Docs Maintenance rule). In
     `00-getting-started.md:29`, describe the default folder as `Fenmark` and add that an
     existing `Mini Diarium` folder is still used.
  2. Edit `website/index.html` hero/nav copy.
  3. Update every hardcoded `https://mini-diarium.com` occurrence in `website/index.html` to
     `https://fenmark.app` — confirmed present (2026-09-20) in: `<meta property="og:url">`
     (`:18`), `<meta property="og:image">` (`:21`), `<meta name="twitter:image">` (`:33`),
     `<link rel="canonical">` (`:36`), `<link rel="alternate" hreflang="x-default">` (`:37`), the
     Schema.org JSON-LD block's `@id`/`url` fields (`:105-157`, at least 8 occurrences), and the
     plain-text footer `<span>mini-diarium.com</span>` (`:967`). This block depends on `fenmark.app`
     already being registered (Task 2.1) so these tags don't point at a domain that doesn't
     resolve yet.
  4. Leave the SourceForge `href` URL untouched (Non-Goal: slug rename); only its visible anchor
     text, if any, may change.
  5. Update the footer's visible support-contact text/`aria-label` (`website/index.html:967`
     area) from "Email Mini Diarium" to reference `Fenmark`, while leaving the
     `mailto:minidiarium@gmail.com` address itself unchanged — per the Open Questions resolution
     (keep the mailbox, change only the visible text).
  6. Update the hand-written pages `website/compare/`, `website/encrypted-journal/`,
     `website/privacy/`, `website/donate/`, `website/newsletter/` (check `website/CLAUDE.md`
     for which pages are generated vs. hand-written before editing), and the
     `mini-diarium.com` references in `website/nginx.conf` (4 hits — check whether they are
     server names that must stay until Task 4.3 cuts over).
  7. Grep-sweep `website/` (excluding `blog/` and generated output) for any remaining
     case-insensitive `mini[- ]?diarium` or `mini-diarium\.com` hit not covered above.
- Validation: `grep -n "sourceforge.net/projects/mini-diarium" website/index.html` still matches
  (URL unchanged); `grep -n "mailto:minidiarium@gmail.com" website/index.html` still matches
  (address unchanged); `grep -c "mini-diarium\.com" website/index.html` returns 0 outside the
  SourceForge/GitHub badge links (Non-Goal exclusions); manual visual check of hero/nav copy
  shows `Fenmark`.
- Notes: None.

#### Task 4.2: Update The Existing Website Rename Banner

- Status: COMPLETED
- Depends On: 4.1
- Objective: The website shows a short "Mini Diarium is now `Fenmark`" note for the transition
  window, in the same spirit as Task 3.4's in-app note.
- Steps:
  1. Reuse the banner already live at `website/index.html:216-239` (commit `87afa29`, styles at
     `:51-60`, handler in `website/js/main.js`). Replace its copy ("The new name has not been
     decided yet") with the transition copy and a link to the Task 4.4 post. Do not add a
     second banner.
  2. Change the dismiss key (`rebrand-banner-dismissed`) in both the inline script and
     `website/js/main.js` (for example to `rebrand-banner-dismissed-v2`), so visitors who
     closed the old message see the new one once. `main.js` is fingerprinted
     (`main.7b4dac3e.js`) — let `website:build-static` regenerate it.
- Validation: Manual visual check; with the old key set in `localStorage`, the banner still
  shows.
- Notes: Removed in Milestone 6, same as Task 3.4. See Open Question 3 about updating the copy
  before Stage 1 ships.

#### Task 4.3: Wire The Domain Redirect

- Status: COMPLETED
- Depends On: 2.1, 4.1
- Objective: `mini-diarium.com/` shows a transition page with a button to `https://fenmark.app/`;
  every other old path 301-redirects to the same path on fenmark.app (see DEC-001).
- Steps:
  1. Configure the redirect at the DNS/hosting layer for `mini-diarium.com` → `fenmark.app`.
- Validation: `curl -sI https://mini-diarium.com/` gives `200` (transition page);
  `curl -sI https://mini-diarium.com/docs/` gives `301` to `https://fenmark.app/docs/`.
- Notes: Keep `mini-diarium.com` registered indefinitely as a forwarder — do not let it lapse.
  In-repo hardcoded `mini-diarium.com` references are Task 4.1 (website) and Task 5.5 (README/
  root docs)'s job, not this task's — this task is DNS configuration only.

#### Task 4.4: Write And Publish The Announcement Blog Post

- Status: COMPLETED
- Depends On: 4.1
- Objective: A new post at `posts-src/YYYY-MM-DD-<slug>.md` explains the rename, generated via
  the standard blog workflow — never hand-crafted HTML in `blog/`.
- Steps:
  1. Write `website/posts-src/YYYY-MM-DD-mini-diarium-is-now-fenmark.md` covering: why
     (Timo's request, the shared "diary/journal naming collision" context), what changes
     (display name only), what doesn't (no data migration, no action needed from users), the
     new domain, and that the remaining surfaces (store listings, install IDs, internal names)
     will move over gradually in later releases. Add one line for macOS DMG users: delete
     `Mini Diarium.app` after installing `Fenmark.app` (Task 3.3 Notes).
  2. Run `cmd.exe /c bun run website:blog` to generate the HTML output.
  3. Publish this post in the same release as Milestone 3/4, not earlier (per the grilling
     session's "publish with Stage 1" decision) — do not merge/deploy it ahead of the actual
     visible rename.
- Validation: The generated post appears under `blog/` with correct rendering; no other historical
  post under `blog/` is modified (`git diff --stat website/blog/` shows only the new post's files
  as additions, no modifications to existing ones).
- Notes: None.

#### Task 4.6: Tell Timo The Name And The Rollout

- Status: TO BE DONE
- Depends On: 4.4
- Objective: Timo Partl learns the new name and the rollout plan when Stage 1 ships, not
  before.
- Steps:
  1. When the Stage 1 release is published, e-mail Timo: the new name `Fenmark`, that the
     app and website now use it, a link to the announcement post, and that the store listings
     and remaining surfaces will follow gradually (Milestone 5).
  2. Add the sent message to the Email Log in `docs/explorations/2026-09-08-rebranding-audit.md`.
- Validation: The Email Log has the new entry.
- Notes: Decided 2026-10-12: until then Timo knows only that the process started, with the
  website banner. Do not announce the name earlier, to him or publicly.

#### Task 4.5: Regenerate The Static Website Build

- Status: COMPLETED
- Depends On: 4.1, 4.2, 4.3, 4.4
- Objective: All `website/docs-src/` and blog changes are reflected in the generated static output,
  including any domain-reference edits from Task 4.1 (depending on 4.3 ensures the rebuild runs
  after, not before, the domain is confirmed wired).
- Steps:
  1. Run `bun run website:build-static` using the **PowerShell tool directly** (not Bash+cmd.exe,
     which can return empty output for this command per root `CLAUDE.md`).
- Validation: The command completes; `git status --porcelain website/` shows only the expected
  generated diffs (the rename content plus `website/sitemap.xml` `lastmod` stamps, which always
  update to the current date per root `CLAUDE.md`).
- Notes: None.

### Milestone 5: Stage 2 — Store Listing Display Names (May Trail Milestone 3/4)

- Status: IN PROGRESS
- Purpose: Update the display-facing fields on each distribution channel without touching any
  reserved identity field. Each sub-task is independent and may land in a different release than
  Milestone 3/4, per the grilling session's "Tier 2 may trail" decision. Task 5.5 (README/root
  docs) is grouped here for numbering convenience only — it is not gated by an external review
  process like 5.1-5.4 are, see its own Notes.
- Exit Criteria: Each channel's listing shows `Fenmark` in its user-facing title/description
  field; every reserved identity field (`Identity/@Name`, `PACKAGE_IDENTIFIER`, tap/cask token,
  SourceForge slug) is confirmed unchanged.

#### Task 5.1: Update MSIX/Microsoft Store DisplayName

- Status: COMPLETED
- Depends On: 1.1
- Objective: The Microsoft Store listing shows `Fenmark`; `Identity/@Name` stays
  `fjrevoredo.MiniDiarium`.
- Steps:
  1. Edit `msix/Package.appxmanifest:34` (`Properties/DisplayName`) and `:51` (visual element
     `DisplayName`) from `Mini Diarium` to `Fenmark`.
  2. Confirm the `<Identity ...>` block (around line 27) is untouched.
  3. Follow `docs/releasing/RELEASING.md` → "Microsoft Store (MSIX)" to submit the updated
     package to Partner Center for product `9PJFTX44ZS43`.
- Validation: `grep -n "Identity" msix/Package.appxmanifest` still shows the original Identity
  Name; Partner Center submission is accepted and the live listing shows `Fenmark`.
- Notes: Per `msix/README.md`'s own note, the Tauri `identifier` and MSIX identity are unrelated
  — this task never touches `com.minidiarium`.

#### Task 5.2: Verify WinGet PackageName Updates Automatically

- Status: COMPLETED
- Depends On: 3.3
- Objective: The next `wingetcreate update` run against `PACKAGE_IDENTIFIER:
  fjrevoredo.MiniDiarium` produces a manifest with `PackageName: Fenmark`, without any change
  to `PACKAGE_IDENTIFIER` itself.
- Steps:
  1. Re-read the Assumption in `## Assumptions`: `wingetcreate update` most likely keeps the
     previous `PackageName` (`.github/workflows/winget-publish.yml:109-114`).
  2. Trigger the existing `winget-publish.yml` flow on the first release built after Task 3.3,
     and read the generated `winget-manifests/` locale file before it is submitted.
  3. If `PackageName` does **not** auto-update (the expected case), open a manual PR against `microsoft/winget-pkgs`
     updating only the `PackageName` field, per
     [winget-pkgs discussion #236595](https://github.com/microsoft/winget-pkgs/discussions/236595)
     — still never touching `PackageIdentifier`.
  4. In the same PR, add `Moniker: fenmark` to the default locale manifest, so
     `winget install fenmark` works before the identifier move.
- Validation: The resulting `winget-pkgs` PR/manifest shows `PackageName: Fenmark`,
  `Moniker: fenmark`, and `PackageIdentifier: fjrevoredo.MiniDiarium` unchanged.
- Notes: The identifier move to `fjrevoredo.Fenmark` belongs to the follow-up identifier
  plan (Task 7.1), not to this plan.

#### Task 5.3: Update Homebrew Cask Display Text

- Status: COMPLETED
- Depends On: 1.1
- Objective: The cask in `fjrevoredo/homebrew-mini-diarium` shows `Fenmark` in its `name`/
  description fields; the tap repo name and cask token are unchanged.
- Steps:
  1. In the `fjrevoredo/homebrew-mini-diarium` tap repo, update the cask's `name` stanza/
     description to `Fenmark`, and the `app "Mini Diarium.app"` stanza to
     `app "Fenmark.app"` — this one is **not** optional: after Task 3.3 the DMG contains
     `Fenmark.app`, so the old stanza breaks `brew install`/`brew upgrade`. It must land with
     the first release that ships Task 3.3; check whether `.github/workflows/homebrew-cask.yml`
     rewrites the stanza automatically. Also update any `zap` paths that name the `.app`.
  2. Confirm the cask token and the tap repo name itself remain `mini-diarium` /
     `homebrew-mini-diarium`.
- Validation: `brew info fjrevoredo/mini-diarium/mini-diarium` (existing install command,
  unchanged) shows `Fenmark` in its description output.
- Notes: `.github/workflows/homebrew-cask.yml:59-60` clones this tap by URL — confirm that URL is
  unaffected by this task.

#### Task 5.4: Update SourceForge Listing Title/Description

- Status: TO BE DONE
- Depends On: 1.1
- Objective: The SourceForge project page shows `Fenmark` as its title/description; the
  project slug (`mini-diarium`) is unchanged.
- Steps:
  1. In SourceForge project settings for `sourceforge.net/projects/mini-diarium/`, update the
     displayed project title and description to `Fenmark`.
- Validation: Visiting `https://sourceforge.net/projects/mini-diarium/` shows `Fenmark` in the
  page title while the URL slug is unchanged.
- Notes: This channel was previously undocumented in this project's `CLAUDE.md` files (found only
  via the 2026-09-08 audit) — consider adding it to root `CLAUDE.md`'s distribution-channels list
  as a follow-up, independent of this plan.

#### Task 5.5: Update README And Root Docs

- Status: COMPLETED
- Depends On: 1.1
- Objective: `README.md`, `CLAUDE.md`, `PHILOSOPHY.md`, `SECURITY.md`, `DONATE.md`,
  `CONTRIBUTING.md`, and `CODE_OF_CONDUCT.md` show `Fenmark` wherever the product is named in
  prose meant for a human reader, and `README.md`'s plain marketing/doc links point at
  `fenmark.app`.
- Steps:
  1. Update each file's product-name prose to `Fenmark`, leaving any technical
     identifier/URL references (repo slug, package identifiers) untouched.
  2. Update `README.md:27` and `README.md:135` — both contain `https://mini-diarium.com` links
     (the header badge line and the "Online user docs" line) — to `https://fenmark.app`. These
     are plain marketing/doc links, not identifier URLs, so they follow the domain cutover like
     `en.ts:802`'s share-message link, not the Non-Goals' identifier exclusions. Leave the
     `github.com/fjrevoredo/mini-diarium` repo-link URLs on the same lines untouched.
  3. Per root `CLAUDE.md` Docs Maintenance rule, update the most specific file first — none of
     these are more specific than root `CLAUDE.md` itself, so ordering among them doesn't matter.
- Validation: `grep -c "Mini Diarium" README.md PHILOSOPHY.md SECURITY.md DONATE.md
  CONTRIBUTING.md CODE_OF_CONDUCT.md` shows 0 for prose mentions (badge URLs/repo links
  containing the old slug are expected and excluded from this count); `grep -n "mini-diarium\.com"
  README.md` returns no output.
- Notes: Despite its task number, this task has no external-review dependency — unlike 5.1-5.4
  (Partner Center, `winget-pkgs`, Homebrew tap PR, SourceForge settings), it is a plain in-repo
  edit fully within the project's control and can ship whenever convenient, including alongside
  Milestone 3/4 rather than waiting on the rest of Milestone 5.

### Milestone 6: Transition Wind-Down

- Status: TO BE DONE
- Purpose: Remove the temporary "formerly Mini Diarium" messaging once the transition window has
  passed.
- Exit Criteria: No transition-note copy remains in-app or on the website.

#### Task 6.1: Remove Transition Messaging

- Status: TO BE DONE
- Depends On: 3.4, 4.2
- Objective: The transition note added in Task 3.4 and Task 4.2 is removed from the app and the
  website, roughly 4-8 weeks after Milestone 3/4 shipped.
- Steps:
  1. Remove the `formerlyMiniDiarium`-style i18n key and its usage from all locale files touched
     in Task 3.5.
  2. Remove the website banner added in Task 4.2.
- Validation: `grep -rn "formerly Mini Diarium" src/ website/` exits 1 with no output; manual
  visual check confirms the note is gone from both surfaces.
- Notes: Timing is calendar-based, not gated on Milestone 5 — per the "Tier 2 may trail" decision,
  store listings may still be catching up when this runs, and that's an accepted state.

### Milestone 7: Cleanup And Final Verification

- Status: IN PROGRESS
- Purpose: Ensure the repository contains only intentional final artifacts, file the deferred
  internal-docs follow-up, and confirm the whole change is verified.
- Exit Criteria: Intermediate artifacts are removed, the `## Pre-flight Checks` list passes, all
  final verification passes, and the plan status is COMPLETED.

#### Task 7.1: File A Follow-Up TODO For Internal-Only References

- Status: COMPLETED
- Depends On: 3.6, 3.7, 4.1, 5.5
- Objective: The ~390 internal-only files (`docs/`, `.claude/`, `.agents/`, `crates/`, `scripts/`,
  code comments) that mention "Mini Diarium" but are never user-visible have a tracked follow-up,
  separate from this plan.
- Steps:
  1. Load the `todo-manager` skill and add a low-priority entry for a repo-wide internal-reference
     sweep, referencing this plan as prior context.
  2. In the same session, add a second low-priority entry: remove the legacy
     `Documents/Mini Diarium` fallback from `default_journal_dir` (Task 3.7 step 4) after a
     few releases, and update `website/docs-src/00-getting-started.md` to match.
  3. In the same session, add a third entry: write a separate plan for the install-identifier
     rename, per `docs/explorations/2026-10-13-rebrand-identifiers-round-2.md`. Decided
     2026-10-13: its own release after Stage 1; WinGet ID `fjrevoredo.Fenmark` plus moniker;
     Homebrew cask token via `cask_renames.json`; binary via `mainBinaryName`; Flatpak ID on the
     new domain (`app.fenmark.Fenmark`) after domain verification; then the GitHub repo and
     tap repo rename; `com.minidiarium`, MSIX Identity, Store ID and SourceForge slug never
     change.
- Validation: All three new TODO entries exist in `docs/todo/TODO.md`.
- Notes: This task does **not** perform the sweep itself — see Non-Goals.

#### Task 7.2: Add CHANGELOG Entry For Stage 1

- Status: COMPLETED
- Depends On: 3.6, 3.7, 3.8, 4.5
- Objective: `CHANGELOG.md` records the Stage 1 (in-app + website) rename as soon as that release
  ships — this does not wait for Milestone 5's externally-gated tasks, which can trail
  indefinitely (Hard Constraint 4).
- Steps:
  1. Add a CHANGELOG entry for the Milestone 3/4 release ("Renamed to `Fenmark`... "),
     including the macOS DMG note (delete `Mini Diarium.app`) and the Windows/Linux in-place
     replacement of the old install.
- Validation: `git diff CHANGELOG.md` shows the Stage 1 entry.
- Notes: None.

#### Task 7.3: Add CHANGELOG Entries For Stage 2

- Status: TO BE DONE
- Depends On: 5.1, 5.2, 5.3, 5.4
- Objective: `CHANGELOG.md` records each Milestone 5 store-listing update as it individually
  lands, not bundled into one entry.
- Steps:
  1. Add a CHANGELOG entry for each Milestone 5 sub-task's release, as they land.
- Validation: `git diff CHANGELOG.md` shows an entry corresponding to each shipped Milestone 5
  sub-task.
- Notes: This task is legitimately allowed to take much longer than the rest of the plan to
  reach COMPLETED, since it's gated on the same external processes as Milestone 5 — that is
  expected, not a stall.

#### Task 7.4: Cleanup Intermediate Artifacts

- Status: TO BE DONE
- Depends On: 6.1, 7.1, 7.2, 7.3
- Objective: No scratch files, temporary scripts, or one-off notes created while executing this
  plan remain in the worktree.
- Steps:
  1. Inspect the worktree for temporary documentation, one-off scripts, scratch tests, generated
     data, logs, and obsolete plan fragments created solely to support this plan's execution.
  2. Remove any that are not part of the intended final repository state.
  3. Keep this plan file itself (untracked, locally excluded) as the record of what was done.
- Validation: `git status --porcelain` contains only the intended final changes for whichever
  milestone(s) are being committed at this point.
- Notes: Do not remove user-provided files or unrelated worktree changes.

#### Task 7.5: Final Verification

- Status: TO BE DONE
- Depends On: 7.4
- Objective: The complete, integrated change passes every project gate.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Run the checks listed under `## Final Verification`.
  3. Fix failures and rerun until verification passes, or record the blocker.
- Validation: All checks pass.
- Notes: None.

## Project Gates

- `cmd.exe /c bun run type-check` — must pass.
- `cmd.exe /c bun run lint` — must pass.
- `cmd.exe /c bun run test:run` — must pass.
- `cargo test --workspace` — must pass; Task 3.7 changes Rust strings that existing tests
  assert.
- `cmd.exe /c bun run validate:locales` — must pass after every locale edit (Milestone 3).
- `cmd.exe /c bun run diagrams:check` — must pass (no diagrams reference the app name, but this
  is a standard gate per root `CLAUDE.md`).
- `cmd.exe /c bun run coverage:diff` — must pass; this plan touches no logic branches, so patch
  coverage should be trivially satisfied, but the gate still runs per repo convention.
- CHANGELOG entry required per stage shipped (Tasks 7.2, 7.3) — `CHANGELOG.md` exists at repo
  root.
- TODO entries via `todo-manager` skill (Tasks 1.2, 7.1) — never hand-assign TODO IDs.
- A git pre-commit hook runs Prettier/`cargo fmt` on staged files automatically; `cmd.exe /c
  bun run format` is available for a full-tree sweep if needed.

## Pre-flight Checks

- [ ] `cmd.exe /c bun run type-check`
- [ ] `cmd.exe /c bun run lint`
- [ ] `cmd.exe /c bun run test:run`
- [ ] `cargo test --workspace`
- [ ] `cmd.exe /c bun run validate:locales`
- [ ] `cmd.exe /c bun run build`
- [ ] `cmd.exe /c bun run diagrams:check`
- [ ] `cmd.exe /c bun run coverage:diff`

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what this plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

Entries live in `docs/plans/2026-09-20-mini-diarium-display-name-rebrand-decisions.md` (14 entries).
The timing rule is unchanged: write an entry before moving to the next task.

## Final Verification

The rename is complete when: every `## Pre-flight Checks` command passes; `grep -rniE
"mini[- ]?diarium" src/ website/index.html website/docs-src/ README.md` (excluding the deliberately
preserved SourceForge/Homebrew/badge URLs and any file covered by Task 7.1's deferred sweep)
returns no unexpected user-visible hits; the Microsoft Store, WinGet, Homebrew, and SourceForge
listings all show `Fenmark`; and `mini-diarium.com` redirects to `fenmark.app`.

## Approval Gate

Approved by Francisco J. Revoredo on 2026-11-01.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python3 .claude/skills/manual-planning/scripts/check-plan.py docs/plans/2026-09-20-mini-diarium-display-name-rebrand-plan.md
0 error(s), 0 warning(s)
```

Run: 2026-11-01 (after Milestones 2-5 and Tasks 7.1-7.2)

## Execution Notes

- Update milestone and task status before starting and after validation.
- Update each task to COMPLETED immediately after its validation passes.
- Mark tasks or milestones BLOCKED with a short reason when progress cannot continue.
- Task numbering is not an execution order. Follow `Depends On`.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
- Milestone 5's tasks are independent of each other and of Milestone 3/4's release timing — do not
  serialize them unless a real dependency exists.
