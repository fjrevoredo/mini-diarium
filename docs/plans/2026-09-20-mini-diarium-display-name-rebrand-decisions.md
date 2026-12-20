# Decision Log: Fenmark display-name rebrand

Companion to `docs/plans/2026-09-20-mini-diarium-display-name-rebrand-plan.md`.

- 2026-09-20 — The Task 2.1 registration happened ahead of Task 1.1: `fenmark.app` was bought
  the day the name was chosen, to avoid squatting. Recorded on 2026-10-12 during revalidation;
  the task status stays TO BE DONE until the plan is approved.
- 2026-10-12 — Plan revalidated against `e1e5790` (v0.7.5). Changes: refreshed line references;
  locales are `.json`; WinGet assumption reversed; added the MSI upgrade-code pin and installer
  upgrade check (Task 3.3), domain links and feedback subject (Task 3.2), Rust strings
  (Task 3.7), Linux metadata (Task 3.8), wider website scope (Task 4.1), reuse of the live
  banner (Task 4.2), and the cask `app` stanza (Task 5.3). Status set to QUESTIONS PENDING
  for Open Questions 2 and 3 and the trademark search.
- 2026-10-12 — Questions resolved the same day: trademark search clear (USPTO + TMview,
  shortlist Rounds 6-7); banner copy unchanged until Stage 1 (OQ3); Stage 1 rollout
  notification waits for Stage 1 (new Task 4.6); default folder option (c) with a temporary legacy fallback (OQ2, Task 3.7
  step 4, removal follow-up in Task 7.1). Status back to READY FOR APPROVAL.
- 2026-10-13 — Identifier round 2
  (`docs/explorations/2026-10-13-rebrand-identifiers-round-2.md`). The bundler source confirms
  that `productName` keys the NSIS uninstall entry and install folder and the .deb/.rpm package
  name. Task 3.3 now adds an NSIS pre-install hook and deb/rpm replacement fields; Tasks 4.4 and
  7.2 add a DMG note; Task 5.2 adds a WinGet moniker. Install-identifier renames go to a
  separate plan (Task 7.1 step 3). Status unchanged.
- 2026-11-01 — Plan approved by the user; work runs on the branch `rebrand/fenmark` (not
  `master`), because the rename lands as one "big bang" change. Task 1.1 diverged from its
  steps: besides `<NEW_NAME>` → `Fenmark` and `<NEW_DOMAIN>` → `fenmark.app`, the plan also had
  case variants (`<new-name-slug>`, `<new-name>`, `<new>.deb` → `fenmark`; `<NewName>` →
  `Fenmark`; `<newname>` → `fenmark`), replaced in the same pass. The XML `<name>` and
  `<productName>` tokens are real names and stay. The original validation (`grep -c` returns 0)
  could never pass, because Task 1.1 must name the tokens it replaces; the validation now
  allows matches only in the lines that describe the substitution.
- 2026-11-01 — Task 2.1: registration confirmed (Namecheap, 2026-09-20). `fenmark.app` resolves
  but returns 503 until Coolify serves the site on it (user action, see Task 4.3).
- 2026-11-01 — Milestone 3 divergences. (a) The installed Tauri CLI is 2.12.4, not 2.11.5; the
  NSIS template, deb/rpm naming, and MSI upgrade-code logic were re-read in 2.12.4 and match
  the plan. (b) The app ships nine locales, not six; all nine got the rename and the new
  `about.formerlyName` key. (c) `StartupWMClass` stays `mini-diarium`: `enable_gtk_app_id` is
  off and no prgname is set, so the WM class comes from the unchanged binary name. This needs a
  real Linux check. (d) Unplanned: `index.html` `<title>`/loading text and a
  `public/notifications.json` announcement entry. (e) `rpm` is not in `bundle.targets`; the rpm
  `conflicts`/`obsoletes` are harmless and ready if rpm is enabled. (f) Validation deferred:
  the Task 3.3 installer upgrade checks (NSIS over 0.7.6, MSI over 0.7.6, deb replace, macOS DMG)
  need VMs and a release build; they are a user step before release.
- 2026-11-01 — Milestone 4 divergences. (a) Task 4.3: the redirect is in-repo in
  `website/nginx.conf` (`mini-diarium.com`, `www.mini-diarium.com`, `www.fenmark.app` → 301
  `https://fenmark.app$request_uri`); Coolify must still attach the domains and TLS. (b) The
  historical `DESCRIPTION_MAP`/`BLUF_MAP` entries keep "Mini Diarium" because they describe
  posts that are not rewritten. (c) Unplanned: `og-cover.png` and its generator now say Fenmark;
  the headline font went from 42 to 36 px because the old headline already ran past the panel.
  (d) Task 4.6 waits for the release; the rollout notification has not been sent.
- 2026-11-01 — Milestone 5 divergences. (a) Task 5.1: the manifest is done; "Fenmark" must be
  reserved in Partner Center before the first Fenmark package is submitted (user action, noted
  in `msix/README.md`). (b) Task 5.2: `wingetcreate update` copies the old `PackageName`, so
  `winget-publish.yml` now rewrites `PackageName` and the `mini-diarium.com` URLs; the upstream
  manifest has no ARP/ProductCode entries. The moniker stays (Stage 2). (c) Task 5.3: the cask
  lives in the tap repo and the workflow only bumped version/sha, so `homebrew-cask.yml` now
  also rewrites `name`, `homepage`, `app`, and the caveats (zap paths untouched; dry-run against
  the live cask). (d) Release asset names (`Mini-Diarium-X.Y.Z-*`) stay: the workflow copies
  bundles by glob, and WinGet, Homebrew, and the website download links depend on those names.
  They move in Stage 2. (e) Task 5.4 (SourceForge) is a user action. (f) Task 5.5 also covered
  `docs/INSTALLATION.md`, `docs/USER_GUIDE.md`, `docs/PRIVACY.md`, `docs/releasing/RELEASING.md`,
  and the SEO skill's domain.
- 2026-11-01 — Task 7.1 filed TODO-0156 (remove the rename bridges), TODO-0157 (Stage 2
  plan), TODO-0158 (internal sweep). Task 7.2 assumes the next version is 0.8.0; the user picks
  the real number and date at release.
- 2026-11-01 — Committed on `rebrand/fenmark`: `25e6f81` app, `4036ba3` website, `07f0d6d` ci,
  `39d5b92` docs, `317af7a` todo. All pre-flight checks passed (diff coverage 94.9%; the
  `prosemirror-dedup` guard times out only under full-suite load). `msstore-publish.yml` has no
  `DisplayName` check, so it needs no change. Open: user actions (4.3 Coolify, 3.3 VM checks,
  WM class, 5.1 reservation, 5.4), release-time 4.6 and 7.3, then 7.4, 7.5, Milestone 6.
- 2026-11-01 — Branch pushed; draft PR #361 (draft until the user's VM installer checks). Three
  more commits: `f5db7bb` (asset fingerprinter skips `website/legacy-domain/`), `ac88bc9`
  (transition page on the old homepage, DEC-001), `fe62284` (CRAP fix: the first CI run failed
  only on `default_journal_dir` CRAP 3 → 4; the legacy folder fallback moved to
  `documents_journal_dir` in `crates/mini-diarium-core/src/config.rs`; baseline not raised).
  CI run 41354364081 after `fe62284`: every check passes except Flatpak (DEC-002). The branch
  merges into `master` with no conflicts. Already verified live: dev-app UI (names, About,
  What's New, default folder), landing page at 1280/375 px, nginx host routing in Docker.

### DEC-001 — Old homepage shows a transition page

- Date: 2026-11-01
- Task: 4.3
- Decision: mini-diarium.com/ (and www.) serves self-contained website/legacy-domain/index.html with a button to fenmark.app; every other path 301s to the same path on fenmark.app; fenmark.app/legacy-domain/ is 404; the fingerprinter skips legacy-domain/.
- Rationale: User request 2026-11-01. Deep-link 301s keep old links and most ranking. Cost: Search Console Change of Address needs a homepage 301, so it is not available while the page is up.

### DEC-002 — Flatpak CI check stays red until release day

- Date: 2026-11-01
- Task: 3.8
- Decision: PR #361 Flatpak (x86_64) job fails only on 'appstreamcli validate': W url-not-reachable, https://fenmark.app returns 503 (Coolify has no container on that domain). No code or CI change: no --no-net flag, homepage stays https://fenmark.app. On release day the user adds the four domains in Coolify, then re-runs the Flatpak job (gh run rerun <id> --failed).
- Rationale: User choice 2026-11-01. Adding the domains early would show the old-name master site on fenmark.app; --no-net would remove the URL check permanently. Cost: PR #361 shows one red check until release day; the Task 3.8 validation is not met until then.

### DEC-003 — Visual identity ships in 0.8.0 with the rename

- Date: 2026-11-01
- Task: 7.2
- Decision: Fast-forwarded rebrand/fenmark from fe62284 to f2be04c (brand/fenmark-visual-identity, 9 commits by the visual-identity session; TODO-0159, plan docs/archive/2026-11-01-fenmark-visual-identity-evolution-plan.md): ribbon logo, wordmark and lockups in docs/brand/, all platform icons, favicons, nav lockup, OG card from og-cover.svg, app favicon fix, unused primary color scale removed. Its '## [Unreleased]' CHANGELOG section folded into '## [0.8.0] - Unreleased'; TODO-0159 archive note updated; TODO-0160 (Flathub screenshots still show Mini Diarium) stays open and does not block 0.8.0.
- Rationale: User decision 2026-11-01: one release changes name and logo together. Overrides the TODO-0159 rule 'merge only after the first Fenmark tag'. Later design work (demo video, docs screenshots, Flathub branding colors, in-app wordmark) goes on a new branch from rebrand/fenmark.

### DEC-004 — Visual polish also ships in 0.8.0

- Date: 2026-11-02
- Task: 7.2
- Decision: Fast-forwarded rebrand/fenmark from 0927770 to 2943ebb (brand/fenmark-visual-polish, 6 commits by the visual-identity session): in-app Wordmark.tsx in Sidebar, PasswordPrompt, JournalPicker, About; Flathub <branding> colors in the metainfo; TODO-0160 acceptance aligned with the Flathub screenshot rules (still open); five docs screenshots as *-v2.webp; homepage demo re-recorded (demo-v2.*, public/demo.gif); three CHANGELOG 0.8.0 lines. website:build-static after the merge changed no file.
- Rationale: Continues DEC-003 (user: integrate the other session's work into PR #361). The other session's pre-commit passed 15/15 on the same tree; a fast-forward keeps that result valid.
