# Exploration: Release process feedback from 0.12.0 & TODO-0218 analysis

- Status: v6, finalized (2026-12-28) — D1–D6 decided and final-pass `claude-opus-5-6` review folded in; ready for TODO-0218 implementation plan
- Question: How do we simplify the release process and cut total release time by at least 5x?
- Started from: "we need to analyse TODO-0218 and propose how to address all the main problems. I want to cut the total time at least 5x"
- Main channels: GitHub, website, Homebrew, Flathub, WinGet, Microsoft Store

## Resume here

- Where we stopped: Final-pass review by `claude-opus-5-6` completed; all findings (H1, H2, M1–M6, L1–L4) folded into v6. Design is now 100% P1-consistent, simpler (one-step `release-promote.yml`, native `tauri bundle`, no release cache, REST API Store check), and ready for planning.
- Open decisions: none (D1–D6 decided; R1 accepted as a median target under P1, contingent on Trial 2 [Thin LTO] and Trial 4 [split macOS]).
- Next step: Write the `manual-planning` implementation plan for TODO-0218 (Milestone 0 = Trials 1–4, then Waves 1–3).

## Scope and assumptions

- **Intent:** Decide which of ideas A–S to accept, reject, or defer, set realistic step-by-step target times, and lock a simple, resilient 100% GitHub-hosted architecture before writing the TODO-0218 implementation plan.
- **In scope:** Release workflow (`.github/workflows/release.yml`), new promotion workflow (`.github/workflows/release-promote.yml`), CI/Nix/Store/Flathub workflows, `nix/package.nix`, `Cargo.toml` release profile, `scripts/release-preflight.mjs`, `scripts/benchmark-pair.mjs`, and release / installed-app-test runbooks.
- **Out of scope:** External store/registry review queues we do not control (WinGet PR merge time, Microsoft Store certification time, Flathub CDN/website sync), Apple Developer ID notarization (app uses ad-hoc signing `signingIdentity: "-"`), self-hosted/local macOS runners (deferred per D1), and writing implementation code.
- **Revalidation & cross-check note (2026-12-28):** Baseline data (Sections 1–8) revalidated against repo files and live Actions runs (`52306883985`, `52336888320`, `33190184892`, `52306079652`). Technical claims cross-checked against official docs and upstream source (Tauri CLI 2.13.1 `bundle.rs`/`desktop.rs`/`app.rs`, Nixpkgs `importNpmLock`, `flatpak-github-actions@v6`, SignPath Foundation terms & pinned action, GitHub Actions caching/concurrency/re-run docs, Partner Center REST API, `msstore-cli`, and `flatpak-builder-lint`) across three independent reviews (`gpt-6.3-astra` and two `claude-opus-5-6` passes; see §13).
- **Assumptions & accepted constraints:**
  - **5× clock definition (median target under P1):** Exact 5× requires **≤ 32 min 48 s** for **Clock 1 (Final commit → GitHub public)** (0.12.0: 164 min) and **≤ 40 min 12 s** for **Clock 2 (Release requested → GitHub public)** (0.12.0: 201 min). Under P1 (100% GitHub-hosted Intel), **R1 is accepted as a median target (~29 min Clock 1 / ~38 min Clock 2)**; a slow Intel runner or a failed Thin LTO trial (D4) will miss 5×. External channel queues (51–80+ min) cannot be cut 5×.
  - **Budget:** $0 recurring infrastructure cost (free GitHub public runners, SignPath Foundation, Coolify VPS).
  - **SignPath production manual approval (future TODO-0109):** SignPath Foundation terms require manual approval for every production release (`signpath.org/terms.html`), and the action's default timeout is 600 s. Today's `test-signing` completes automatically; when `release-signing` goes live, the timeout must be raised and the maintainer must approve both signing requests during the RC wave.

---

## Executive summary (TODO-0218)

With **D1 = P1 (100% GitHub-hosted)** decided, the architecture becomes significantly **simpler and cleaner** than the hybrid P2 alternative:

- **Zero custom macOS signing/DMG scripts (H1):** Tauri CLI 2.13.1's built-in `bun run tauri bundle --target universal-apple-darwin` bundles and signs inside-out automatically after `lipo -create` joins the two parallel Intel builds (`x86_64` and `aarch64`).
- **One-step promotion on tag push (M1):** Because all 5 installers come from the RC workflow run (no local DMG upload), pushing the annotated tag `vX.Y.Z` (carrying `rc_run_id` and the 5 verified SHA-256 digests) triggers **`release-promote.yml`** directly (~1–2 min), with a `workflow_dispatch` recovery trigger on `master`.
- **No release build cache (M2 — Idea D rejected):** GitHub evicts unused caches after 7 days, and 5 of the last 6 release intervals (0.8.0–0.11.0) were 9–16 days. Dropping Idea D keeps published builds 100% clean-room and avoids touching the 10 GiB cache quota.
- **Faster, race-free Store check (M5):** Query the Partner Center REST API on `ubuntu-latest` (< 1 min, zero `FileUploadUrl` exposure) in parallel during the macOS smoke test, AND add the same pending-submission guard inside `msstore-publish.yml` right before `msstore publish`.
- **Lean release-commit CI (M6 — D3):** Match exact commit message `^chore\(release\): [0-9]+\.[0-9]+\.[0-9]+$` in `ci.yml` `changes` to run Clippy-only (~8 min) on macOS and skip the duplicate CI Windows build (~12 min), freeing runners and staying under GitHub Free's 20-job / 5-macOS concurrency limit.
- **Forecast (P1 + Thin LTO + D3):** Final commit → GitHub public drops from **164 min → ~29 min median (~5.6×)** (~36 min slow runner); Release requested → GitHub public drops from **201 min → ~38 min median (~5.3×)**. **Trials 2 (Thin LTO) and 4 (split macOS) are the gates for hitting 5×.**

## Requirements

| ID | Requirement | Kind | Source |
|---|---|---|---|
| R1 | Cut controllable release time by **≥ 5× median** (Clock 1: Final commit → GitHub ≤ 32:48; Clock 2: Request → GitHub ≤ 40:12) | target (median under P1) | User request + D1 decision (2026-12-28) |
| R2 | Preserve public-repo security: no untrusted PR can ever execute on maintainer hardware or access release secrets | gate | `PHILOSOPHY.md`, GitHub Actions security docs |
| R3 | Tested installers match published installers (strict provenance: RC run ID + 5 SHA-256 digests in annotated tag, signed artifact name separation, no untested fallback) | gate | `installed-app-tests` runbook, review H1/M1 |
| R4 | $0 recurring infrastructure cost (compatible with free OSS / SignPath / personal GitHub repo) | criterion | `docs/releasing/RELEASING.md`, repo setup |
| R5 | Simple and resilient: few moving parts, native Tauri bundler, clean recovery if promotion fails | criterion | Default + user request (2026-12-28) |
| R6 | Every idea (A–S) has an explicit Accept / Reject / Defer verdict with reason and target time | gate | TODO-0218 acceptance criteria |

## Proposals comparison (finalized)

| Option | R1 (≥ 5× median) | R2 (Security) | R3 (Tested = Published) | R4 ($0 cost) | R5 (Simplicity / resilience) | Final commit → GitHub (median / slow) | Request → GitHub (median / slow) |
|---|---|---|---|---|---|---|---|
| **Status quo (0.12.0)** | ✗ (1.0×) | ✓ | ✗ (rebuilt on tag) | ✓ | Baseline | 164 min | 201 min |
| **P1 (Chosen): 100% GitHub-hosted + Thin LTO + D3** | **✓ median (~5.6×)** *(~36 min slow runner; fails if D4 fails)* | ✓ | ✓ (one-step `release-promote.yml`, 100% clean-room CI) | ✓ | **✓** (all in GH Actions; native `tauri bundle`; no cache quota/local upload) | **~29 min / ~36 min** | **~38 min / ~45 min** |
| *P2 (Not chosen — archived): Hybrid GH + local M1 Pro* | *✓ (5.9–9.1×)* | *✓* | *~ (requires Rule 1 exception)* | *✓* | *~ (local build + post-tag upload)* | *~18–21 min* | *~27–31 min* |

*Screened out (see §11):* Self-hosted GitHub runner on public personal repo (fails R2), GitHub Larger Runners `macos_xl` (requires paid GitHub Team/Enterprise Organization plan, fails R4/availability).

## Decided architecture

**Chosen (2026-12-28): P1 (100% GitHub-hosted, split macOS Intel + `lipo` + native `tauri bundle`) + Shared Foundation + D3 (`ci.yml` Clippy-only macOS & skip duplicate Windows on release commits) + D4 (Thin LTO gated on Trial 2) + D6 (conditional P0 approval).** Review returning to `macos-latest` arm64 (Idea E) once `macos-capacity.yml` passes 3 consecutive weeks.

## Decisions (D1–D6 — all decided 2026-12-28)

| ID | Question | Recommended | User answer (date) |
|---|---|---|---|
| D1 | macOS build path: **P2** (local M1 Pro) or **P1** (100% GitHub Intel split-arch)? | P2 | **P1** (2026-12-28) — keep 100% GitHub-hosted; only consider a dedicated runner later if an older battery-less Intel Mac is revived |
| D2 | Windows SignPath signing in promote-on-tag (Idea F): sign **during** the RC build on `master` (`sign_windows=true`, 2 SignPath requests: `.msi` + `.exe`)? *(Note: `test-signing` worked on `33190184892`; future `release-signing` under SignPath Foundation terms requires manual approval for every release and a raised timeout > 600 s.)* | Sign during RC build | **Sign during RC build** (2026-12-28) |
| D3 | On release commits (`^chore\(release\): [0-9]+\.[0-9]+\.[0-9]+$`), run `ci.yml` macOS as **Clippy-only (~8 min)** and **skip the duplicate CI Windows build (~12 min)**? | Yes | **Yes** (2026-12-28) — frees Intel/Windows runners and stays under Free-plan concurrency limits |
| D4 | Switch `[profile.release]` from `lto = true` to `lto = "thin"` (Idea C) if a controlled fat-vs-thin comparison on the same commit shows **< 5% binary size delta** and **< 5% benchmark regression**? *(Also updates `scripts/benchmark-pair.mjs:107-108` if adopted.)* | Yes | **Yes** (2026-12-28) — gated on Trial 2 (< 5% size / < 5% perf) |
| D5 | Confirm **Reject** on Idea R (Flathub PR before tag) and Idea S (MS Store before macOS)? | Reject both | **Reject both R and S** (2026-12-28) |
| D6 | Release authority model (Idea O): **conditional upfront approval at P0** (auto-tag if CI + Nix + smoke tests + final Store check pass and SHA is unchanged; any failure/change revokes approval)? *(Note: once SignPath `release-signing` goes live, maintainer still approves the 2 SignPath signing requests during the RC wave.)* | Conditional upfront approval | **Conditional upfront approval at P0** (2026-12-28) |

**Consequences of D1 = P1 + Final Review (2026-12-28):**
- **Idea A** is **Accepted** (simplified via native `bun run tauri bundle --target universal-apple-darwin` — zero custom signing/DMG scripts). **Idea B** is **Deferred**. **Idea D** (release cache) is **Rejected** (7-day GitHub eviction vs 9–16 day release gaps).
- **One-step promotion:** Tag push triggers `release-promote.yml` directly (no 2-step draft wait, no local DMG upload, no `platforms` input, no `release-manifest.json`, no `installed-app-tests` Rule 1 exception).
- **R1 is a median target (~29 min Clock 1 / ~38 min Clock 2)**, contingent on Trial 2 (Thin LTO) and Trial 4 (split macOS) passing.

---

## Original 0.12.0 measured data (revalidated 2026-12-28)

### How to read this

- All times are UTC, on 2026-12-28 if there is no date.
- **Measured** values come from the GitHub Actions API and job logs, Git, the pull requests, and the log of the agent session that made the release.
- **Estimates** and **ideas** are marked. No idea is tested.
- Main runs: CI `52306883985`, test installers `52314908758`, release `52327810967`, and the 0.11.0 release `51993028239`.

## 1. Result

| From                        | To                                               | Time           |
| --------------------------- | ------------------------------------------------ | -------------- |
| Release requested (13:02)   | Public on GitHub (16:23:54)                      | 3 h 21 min     |
| Final commit pushed (13:40) | Tag pushed (15:37:36)                            | 1 h 58 min     |
| Tag                         | Public on GitHub                                 | 46 min         |
| Final commit                | Public on GitHub                                 | **2 h 44 min** |
| Final commit                | Flathub PR merged, our last step (16:43:48)      | 3 h 4 min      |
| Final commit                | WinGet (17:13:27) and Microsoft Store (17:14:43) | **3 h 35 min** |
| Final commit                | Flathub repository has 0.12.0 (16:59:18)         | 3 h 19 min     |
| Final commit                | Flathub website shows 0.12.0 (17:44:47)          | **4 h 5 min**  |

The main causes:

1. **macOS decides the length of each round.** In the release run, Linux and Windows were ready at 15:46 and 15:49. macOS was ready at 16:24. All channels waited 35 minutes only for macOS.
2. **The rounds run in series.** CI, then test installers, then tests, then a new build for the tag.
3. **The tested files are not the published files.** The tag builds the same commit again.
4. **The preparation needs more than one CI round.** Two complete rounds and one cancelled round ran before the tag.
5. **Much time is waiting, not work.** The version change with all its texts and local checks needed less than 3 minutes.

## 2. The critical path

These steps ran one after the other. Together they are the 3 h 21 min.

| Step                                                     | Time           | Min |
| -------------------------------------------------------- | -------------- | --- |
| Preflight, `zbus` security update, local checks          | 13:02 to 13:09 | 7   |
| CI on the preparation commit                             | 13:09 to 13:32 | 23  |
| Version change, release texts, approval, local checks    | 13:33 to 13:35 | 3   |
| Nix run with the old hash, then the correction           | 13:35 to 13:40 | 5   |
| CI on the final commit                                   | 13:40 to 14:04 | 24  |
| No work: the maintainer was away and the session was off | 14:04 to 14:25 | 21  |
| Test installers, until macOS was ready                   | 14:25 to 15:16 | 51  |
| macOS smoke test                                         | 15:16 to 15:23 | 7   |
| Partner Center check                                     | 15:23 to 15:37 | 14  |
| Release run                                              | 15:37 to 16:24 | 46  |

## 3. Timeline (measured)

| Time           | Event                                                                | Note                                                                     |
| -------------- | -------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| 05:31          | `4248d16d`, the last commit with a change of app code                | Later commits change one dependency, versions, texts and the Nix hash    |
| 13:02          | The maintainer asks for the release                                  |                                                                          |
| 13:03          | Preflight fails: `cargo audit`                                       | RUSTSEC-2026-0724 in `zbus` 5.19.0                                       |
| 13:09          | `e3082d50` (`zbus`) and `af078d53` (version name in the docs) pushed |                                                                          |
| 13:09 to 13:32 | CI on `af078d53`                                                     | 22.7 min                                                                 |
| 13:33          | Release texts shown and approved                                     |                                                                          |
| 13:35          | `4ae37ce2`, the release commit, pushed                               |                                                                          |
| 13:36:23       | Nix fails: old `npmDepsHash`                                         | Expected. `package-lock.json` contains the version                       |
| 13:39:48       | The session sees the failure                                         | 3.4 min lost between the failure and the reaction                        |
| 13:40          | `3152c2e4` corrects the hash                                         | CI on `4ae37ce2` is cancelled after 5 min                                |
| 13:40 to 14:04 | CI on `3152c2e4`                                                     | 24 min. All jobs except macOS ended by 13:53                             |
| 14:25          | The maintainer asks for smoke tests of the installed app             |                                                                          |
| 14:25:55       | Test installers started (manual run of `release.yml`)                |                                                                          |
| 14:34:47       | Linux test installers ready                                          | Job: 8.7 min                                                             |
| 14:38:56       | Windows test installer ready                                         | Job: 12.9 min                                                            |
| 14:40          | Windows smoke test: PASS                                             | Download and test: 1 min                                                 |
| 14:44          | Flatpak built from the manifest on the Linux test machine            | About 18 min, with about 3 min lost on DNS                               |
| 14:46          | Flatpak smoke test: PASS                                             |                                                                          |
| 14:59          | The maintainer approves the publication if macOS passes              |                                                                          |
| 15:15:59       | macOS test installer ready                                           | 6 min in the queue, then a 44 min job                                    |
| 15:22          | macOS smoke test: PASS (12 of 12)                                    | About 6 min                                                              |
| 15:23 to 15:37 | Partner Center check                                                 | The browser connection failed. A second method worked in less than 1 min |
| 15:37:36       | Tag `v0.12.0` pushed                                                 | Release run starts at 15:37:38                                           |
| 15:46:12       | Linux release build ready                                            | Job: 8.1 min                                                             |
| 15:48:55       | Windows release build ready and signed                               | Job: 10.9 min. The signing needed less than 1 min                        |
| 16:23:42       | macOS release build ready                                            | 5 min in the queue, then a 40.6 min job                                  |
| 16:23:54       | **Release public on GitHub**                                         |                                                                          |
| 16:24:13       | Homebrew cask updated                                                |                                                                          |
| 16:24:35       | Flathub update PR 34 opened                                          |                                                                          |
| 16:24:56       | WinGet PR 519891 opened                                              |                                                                          |
| 16:25:33       | Website live with 0.12.0                                             |                                                                          |
| 16:29:50       | Microsoft Store workflow complete                                    | The upload and commit needed 4 min                                       |
| 16:34:36       | Benchmark snapshot published                                         | Not on the critical path                                                 |
| 16:41:50       | Flathub test build ready                                             | 5 min queue, 12 min build                                                |
| 16:43:48       | Flathub PR merged after a test of that build                         | The test needed about 1.5 min                                            |
| 16:59:18       | Flathub repository updated: users can install 0.12.0                 | 15.5 min after the merge, for one more build and the publication         |
| 17:13:27       | WinGet PR merged                                                     |                                                                          |
| 17:14:43       | Microsoft Store shows 0.12.0                                         | Checked every 2.5 min                                                    |
| 17:44:47       | Flathub website shows 0.12.0                                         | Checked every 2.5 min. 46 min after the repository update                |

## 4. Comparison with earlier releases (measured)

### Time from the tag to each channel

| Channel            | 0.11.0       | 0.12.0  |
| ------------------ | ------------ | ------- |
| GitHub             | 43 min       | 46 min  |
| Homebrew           | 43 min       | 47 min  |
| Website            | Not measured | 48 min  |
| Flathub PR merged  | 78 min       | 66 min  |
| Flathub repository | 96 min       | 82 min  |
| Flathub website    | Not measured | 127 min |
| WinGet PR merged   | 92 min       | 96 min  |
| Microsoft Store    | Not measured | 97 min  |

### macOS release job

| Version       | Runner                 | Job      | Before the job started                                                          |
| ------------- | ---------------------- | -------- | ------------------------------------------------------------------------------- |
| 0.8.1         | `macos-latest` (arm64) | 14.0 min | No delay                                                                        |
| 0.9.0         | `macos-latest`         | 23.0 min | 1 attempt cancelled after 15 min without a machine, then 6 min in the queue     |
| 0.10.0        | `macos-latest`         | 14.3 min | 2 attempts cancelled after 15 min. The third started 2 h 22 min after the first |
| 0.10.1        | `macos-latest`         | 20.3 min | 1 attempt cancelled after 15 min                                                |
| 0.11.0        | `macos-26-intel`       | 42.2 min | No delay                                                                        |
| 0.12.0 (test) | `macos-26-intel`       | 44.1 min | 6 min in the queue                                                              |
| 0.12.0        | `macos-26-intel`       | 40.6 min | 5 min in the queue                                                              |

Three manual runs on the Intel runner on 2026-12-24 needed 29, 32 and 39 minutes.

The change to Intel (PR #447) removed the cancelled jobs, but the job became two to three times longer. For 0.10.0, the missing arm64 machines delayed the release to 2 h 37 min after the tag.

### External time after the release is public

| Channel                               | Measured                                                                           |
| ------------------------------------- | ---------------------------------------------------------------------------------- |
| WinGet, PR to merge                   | 47 min to 5 h 28 min in the last seven releases. 0.12.0: 49 min                    |
| Flathub, PR to merge                  | 17 to 35 min in the last four releases. 0.12.0: 19 min                             |
| Flathub, merge to repository          | 15 to 18 min in the last five releases, 1 h 8 min to 2 h 48 min in the five before |
| Flathub, repository to website        | 46 min for 0.12.0. No other data                                                   |
| Microsoft Store, submission to public | About 45 min for 0.12.0. No other data                                             |

**Consequence:** changes to our builds cannot make all channels ready in less than about 50 minutes after the publication, unless a channel can start before it.

## 5. Where the time goes, and ideas

### 5.1 macOS

- The release job builds two architectures **in series** on one Intel machine, with full LTO and no build cache. In the 0.12.0 release run, the two Rust builds needed 22.0 and 14.8 min (0.11.0: 24.1 and 14.2 min). The bundle step needed about 1 min.
- The CI job is a **different** build: only x86_64, thin LTO, `opt-level` 2, with a cache of the dependencies' sources but not of the compiled files. Its Rust build needed 12.7 min, and Clippy before it needed 7.0 min. So a green CI does not test the universal build.
- `ci.yml` says that GitHub has too few arm64 Macs until early 2027. `macos-capacity.yml` checks this every Wednesday. Only one run exists, started by hand on 2026-12-24. It passed. No weekly run was due yet.

Ideas:

- **A. Build the two architectures in two parallel jobs**, then join them with `lipo`. Estimate: the job time goes from 41 to about 27 min, because the longer half decides. The combined app needs a new signature, and a third macOS job can wait in the queue again. [DEC-024](../archive/2026-12-13-pipeline-optimization-decisions.md) rejected this split when the job needed 14 min on arm64 and Windows needed 12 min. That reason is no longer valid: macOS now needs 41 min and Windows 11 min.
- **B. Use an own Apple silicon Mac as a runner for the release**, with the Intel runner as the fallback. The repo is public, so check the security first: no pull request may ever run on that machine.
- **C. Use thin LTO for the release.** Measure build time, file size and app speed first.
- **D. Use a build cache in the release run.** A cache saved by a tag run is not visible to the next tag, so a `master` job must write it. Decide first if a published file may come from a cache.
- **E. Return to arm64 runners** when `macos-capacity.yml` passes three times. Measured before: 14 to 23 min for the same universal build.

### 5.2 The same commit is built again and again

For `3152c2e4`, Windows and macOS were built three times (CI, test installers, release). Linux packages were built more often, because Flatpak and Nix build from source.

- **F. Build once, then publish the tested files.** The build runs on the release commit. The tag run finds these files by commit SHA and checksum, signs the Windows files, and publishes. Estimate: tag to GitHub goes from 46 min to a few minutes. Open questions:
  - The test files have the name `dev-<sha>`, not the version.
  - Signing changes the Windows files after the test. An alternative is to sign the test files, which uses SignPath quota.
  - The tag run must prove that the files come from the same commit and workflow, and that they are not expired.
  - A published release cannot be changed, so all files must be ready before the publication.
- **G. Start the test installers with the push of the release commit**, in parallel with CI. In this release they started 46 min after the push.

### 5.3 Preparation commits

- Preflight requires a green CI on `HEAD` before the version change. A correction in the preparation therefore costs one complete CI round.
- The version change always makes `npmDepsHash` old. The runbook expects a failed Nix run and a second commit.

Ideas:

- **H. Calculate the Nix hash before the release commit**, for example with `prefetch-npm-deps` in a container or a manual workflow. Then one commit is sufficient.
- **I. Put the preparation, the version and the hash in one push**, and require a green CI only on that commit. This would have saved about 28 min here.
- **J. Run `cargo audit` every day**, so that a security notice does not appear for the first time in the preflight.
- **K. React faster to a result.** The watcher in the session saw the Nix failure after 3.4 min.

### 5.4 Tests of the installed app

- The tests were short: 1 min on Windows and about 6 min on macOS. The preparation was the longer part: the scripts for the new features were written during the release.
- The tests on three systems ran in parallel. This worked well.
- The macOS test found one cosmetic fault that is not in the other tests: no space above the result in the export dialog. Fixed after the release in `49a8f461`.
- The Linux test machine built the Flatpak itself (about 18 min), although CI builds a Flatpak of the same commit.

Ideas:

- **L. Put the smoke scripts of this release in the repo** as a standard quick test, and describe that level in the runbook. Now the runbook has only the complete procedure and the test of one feature.
- **M. Keep the CI Flatpak as an artifact**, so that the test machine only installs it.
- **N. Write the check for a feature when the feature is made**, not on the release day.

### 5.5 Questions and waiting for people

- The release stopped for the version, the release texts, the test level, the publication and the browser permission.
- The question about tests of the installed app came 21 min after the green CI, and the builds started only then.

Ideas:

- **O. Ask all questions at the start:** version, texts, test level, and "publish if all tests pass".
- **P. Keep the release texts ready all the time**, so that the release day needs only a short check. In this release, one entry was in the section of the wrong version, and seven entries were written for developers.

### 5.6 Channels

- **Q. Read the Partner Center state with the Store API** and the credentials that CI already uses, so that no browser is necessary. Check first if the API shows a submission that was started in Partner Center.
- **R. Start the Flathub test build before the publication.** The manifest builds from the commit, not from the release files. Check first how Flathub handles a PR for a commit without a public release.
- **S. Submit to the Microsoft Store before macOS is ready.** The Store package comes from the Windows job, which was ready 35 min before the publication. Risk: the Store can then show a version that is not public on GitHub.
- WinGet and Homebrew need the public files, so they cannot start earlier.

## 6. Possible target (estimate, to discuss)

| Step                                             | 0.12.0                          | Possible                            | With                 |
| ------------------------------------------------ | ------------------------------- | ----------------------------------- | -------------------- |
| CI rounds before the tag                         | 2 complete, 1 cancelled         | 1                                   | H, I                 |
| Final commit to tested installers on all systems | 1 h 42 min                      | About 1 h. About 40 min with idea A | G, L, then A, B or E |
| Checks between the tests and the tag             | 15 min                          | 1 to 2 min                          | O, Q                 |
| Tag to GitHub                                    | 46 min                          | A few minutes                       | F                    |
| **Final commit to GitHub**                       | **2 h 44 min**                  | **45 to 70 min**                    | All of the above     |
| GitHub to the last channel                       | 51 min. Flathub website: 81 min | About the same                      | R and S can help     |

Suggested order for the analysis: **F and G** first, because together they remove one complete macOS build and one waiting period. Then **A, B or E**, because each remaining build gets faster. Then the small changes **H, I, O and Q**.

## 7. Problems during this release

| Time         | Problem                                                                                                 | Effect                                   | Solution                                                                                                                 |
| ------------ | ------------------------------------------------------------------------------------------------------- | ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| 13:03        | `cargo audit`: RUSTSEC-2026-0724 in `zbus` 5.19.0                                                       | One more commit and CI round             | Update to 5.19.1                                                                                                         |
| 13:36        | Old Nix hash after the version change                                                                   | 5 min, and CI started again              | Correction commit                                                                                                        |
| 14:27        | The Linux test machine could not resolve names                                                          | About 3 min                              | The Flatpak source generator made about 2,000 DNS queries, more than the limit of the local DNS server. Fixed in PR #469 |
| 14:30        | Another program blocked the Windows installer service (`msiexec` code 1618)                             | About 1 min                              | Unpack the MSI with 7-Zip. The file `Path` in it is the program                                                          |
| 14:31        | The test picture was damaged                                                                            | Less than 1 min                          | The app refused it correctly. Use a valid picture                                                                        |
| 14:31, 15:43 | No free macOS runner                                                                                    | 6 and 5 min                              | None                                                                                                                     |
| 14:44        | Linux test: the menu bar moves the page 25 px down, so a real mouse click was too high                  | About 1 min. It looked like an app fault | Correct the position in the script                                                                                       |
| 15:23        | The browser tool could not connect: each attempt opens a new permission request that expires after 60 s | 14 min                                   | The Claude browser extension works without this request. The runbook does not have this second method                    |

## 8. Missing data

- Microsoft Store publication times and Flathub website times of earlier releases. One release is not enough for a trend.
- The effect of thin LTO on the released app.
- Two Intel runs of the same workflow differ by up to 15 min (29 to 44 min). The cause is not known, so one measurement cannot prove a gain.

## Related documents

- [Pipeline optimization proposal](2026-12-13-pipeline-optimization-proposal.md), and the [decisions](../archive/2026-12-13-pipeline-optimization-decisions.md) of the finished plan
- [Release automation](2026-11-15-release-automation.md)
- [Release runbook](../../.agents/skills/runbooks/skills/release/ENTRY.md)

---

## 9. Idea-by-idea evaluation (Ideas A to S)

Every idea from Section 5 is evaluated below against requirements R1–R6.

| ID | Idea | Verdict | Reason & evidence | Est. saving |
|---|---|---|---|---|
| **A** | Split macOS universal into 2 parallel jobs (`x86_64` + `aarch64`) + `lipo` + native `tauri bundle` | **Accept (D1 = P1)** | Each half runs `bun run tauri build --no-bundle --target <arch>` and uploads its binary; the join job runs `lipo -create`, `chmod +x`, and **`bun run tauri bundle --target universal-apple-darwin`** (Tauri CLI 2.13.1 signs inside-out and builds the DMG natively — zero custom signing/DMG scripts). Keep `codesign --verify` and `lipo -archs` checks. Measure Cargo multi-`--target` single-job as fallback in Trial 4. | ~20 min total w/ Thin LTO (estimate) |
| **B** | Own Apple Silicon Mac (`machine.macbook-pro`, M1 Pro) for macOS release builds | **Defer (D1 = P1) / Reject GH self-hosted runner** | Maintainer chose 100% GitHub-hosted (P1) for now; only consider a dedicated machine later if an older battery-less Intel Mac is revived (and never as an unrestricted public-repo self-hosted runner). | Deferred |
| **C** | Use `lto = "thin"` for release builds | **Accept (D4 — linchpin for 5×)** | Logs of `3152c2e4` already show core-crate-to-end on x86_64 macOS took **10:35** (Fat LTO) vs **5:10** (Thin LTO, `opt-level 2`). P1 reaches 5× median (~29 min) **only with Thin LTO** (Fat LTO stays ≥ 35 min). Gate: Trial 2 compares separate fat vs thin builds of the same commit (< 5% size delta, < 5% perf regression); update `scripts/benchmark-pair.mjs:107-108` if adopted. | **~5–10 min** (on macOS critical path) |
| **D** | Use a build cache in release builds | **Reject (M2)** | GitHub evicts caches unused for **7 days** (`docs.github.com`); 5 of the last 6 release gaps (0.8.0–0.11.0) were **9–16 days**, so RC caches would usually be expired anyway. Dropping D keeps published builds 100% clean-room and avoids touching the 10 GiB cache quota. | 0 (removed complexity) |
| **E** | Return to `macos-latest` (arm64) after 3 consecutive `macos-capacity.yml` passes | **Defer (manual review trigger)** | `macos-capacity.yml:15-20` probes availability weekly (Wednesdays); 3 passes is a **manual** review trigger to migrate runners (not automatic, and runtime must be re-measured). Expected early 2027 (`discussions/211885`). | Future review trigger |
| **F** | Build once, promote tested files on tag | **Accept (Core — 1-step `release-promote.yml`)** | **Biggest single win.** With P1 (no local DMG upload), pushing annotated tag `vX.Y.Z` (carrying `rc_run_id` and the 5 verified SHA-256 digests) triggers **`release-promote.yml`** directly (~1–2 min). Also supports `workflow_dispatch` with `tag` on `master` for recovery. Unsigned Windows RC builds use a distinct artifact name so they can never be promoted. **No untested full-build fallback.** Keep `Build Release (windows)` (`msstore-publish.yml:131`) and download `frontend-sizes` from `rc_run_id` (`release.yml:475`). | **~44 min** |
| **G** | Start RC/test installers in parallel with CI on release commit push | **Accept (Core)** | In 0.12.0, test installers waited 24 min (CI) + 21 min (human gap) = 45 min before starting. Dispatching `release.yml` immediately on the single release commit push overlaps CI, Nix, and installer builds. Add runbook rule: **no push to `master` during the parallel wave** (`ci.yml:14` cancels running CI). | **~24–45 min** |
| **H** | Eliminate stale Nix `npmDepsHash` via `importNpmLock` | **Accept (gated on Trial 1)** | In `4ae37ce2`, bumping only `"version"` in `package-lock.json` broke `npmDepsHash`. Verified against pinned nixpkgs (`331800de`): `importNpmLock.npmConfigHook` explicitly supports `--legacy-peer-deps`, `buildNpmPackage` accepts both overrides, and all 977 non-root entries in `package-lock.json` have `integrity` hashes. Migration scope includes `.agents/skills/sync-lockfiles/SKILL.md`, `nix.yml` diagnostics, and retiring `scripts/release-nix-hash.mjs`. | **~5 min** + 1 fewer commit |
| **I** | Combine prep fixes, version bump, and release notes in one push (one CI round) | **Accept (Core)** | `release-preflight.mjs:25,29` refuses unpushed commits and requires green CI on `HEAD` *before* bumping. Relax both checks so prep + bump land in one push, move `latest-changelog.md` validation into preflight (fail fast before the parallel wave), and require green CI + Nix on the final release commit before tagging. | **~23 min** (when prep needed) |
| **J** | Run `cargo audit` on a daily schedule | **Accept** | Reduces release-day `RUSTSEC-*` surprises (like `zbus` 5.19.0 in 0.12.0), though same-day advisories can still occur. Tiny `ubuntu-latest` scheduled workflow (~30 s/day). | Reduces surprise prep rounds |
| **K** | React faster to CI/Nix results | **Accept** | Use reactive background `gh run watch` notifications instead of slow polling. Non-additive with H. | Minor |
| **L** | Commit standard quick smoke-test scripts + define "release smoke" tier in runbook | **Accept (prioritize macOS script first)** | **macOS smoke test (6–7 min) is on the critical path**, so write/commit the macOS smoke script first, followed by Windows and Linux. Fixes recurring traps (25 px Linux menu bar offset, valid fixture image, 7-Zip MSI unpack fallback). | ~5–10 min prep + fewer false fails |
| **M** | Keep CI Flatpak build as an artifact (`build-bundle: true` on `master`) | **Accept** | `ci.yml:677` sets `build-bundle: false` (pinned `flatpak-builder@v6` defaults `upload-artifact: true`). Setting `build-bundle: ${{ github.ref == 'refs/heads/master' }}` with an explicit `artifact-name` exports the `.flatpak` after the ~9-min CI Flatpak job, cutting Linux Flatpak test prep from ~18 min to ~2–3 min. | **~15 min** (Linux lane) |
| **N** | Write feature smoke checks when the feature is built | **Accept** | Process habit in PR/post-task checklist; removes release-day test design work. | ~5 min |
| **O** | Ask all maintainer questions upfront in one batch at release start | **Accept (D6 decided)** | Conditional upfront approval at P0 with strict invalidation rules removes the 21-min mid-release gap. Note: once SignPath `release-signing` goes live (TODO-0109), maintainer still approves the 2 signing requests during the RC wave. | **~21 min** |
| **P** | Keep `CHANGELOG.md` entries user-facing as PRs land | **Accept** | Avoids release-day rewrites (7 entries in 0.12.0) and misfiled versions. Reinforce in post-task checklist. | ~2–5 min |
| **Q** | Read Partner Center state via REST API on `ubuntu-latest` + guard inside `msstore-publish.yml` | **Accept (gated on Trial 3)** | Query `GET .../applications/{id}` on `ubuntu-latest` (< 1 min, no `FileUploadUrl` in response; filter published submission with `jq` for live version) **in parallel during the macOS smoke test** (0 min on critical path), AND add the same pending-submission guard inside `msstore-publish.yml` right before `msstore publish` to close the race. Keep browser fallback. | **~14 min** |
| **R** | Open Flathub update PR before GitHub release is public | **Reject (D5)** | Pollutes public Flathub repo on any abort and conflicts with `flathub-publish.yml`'s tag-commit workflow. | 0 (avoided risk) |
| **S** | Submit to Microsoft Store before macOS is ready | **Reject (D5)** | Unacceptable risk of publishing a version before macOS passes or burning a version number if macOS smoke tests fail. | 0 (avoided risk) |

---

## 10. Target time budget (decided P1 + Thin LTO + D3, estimate)

```mermaid
flowchart LR
    P0["P0–P3: Upfront approval + preflight (incl. changelog check)<br/>+ single-commit bump + local checks + push<br/>(9 min)"]
    subgraph PAR ["Parallel wave — no pushes to master (estimate: ~27 min median / ~34 min slow)"]
        CI["ci.yml (D3): Linux/E2E 13 min | macOS Clippy-only 8 min<br/>(duplicate CI Windows skipped)"]
        FP["CI Flatpak (9 min) + bundle download + smoke (3 min) = 12 min"]
        NIX["nix.yml via importNpmLock (H): 9 min (1st try)"]
        LIN["Linux RC build (Thin LTO): ~7 min"]
        WIN["Windows RC build (Thin LTO, signed) + smoke (L): ~10 min"]
        MAC["macOS RC split (A, Thin LTO): ~20 min<br/>+ macOS smoke (L): ~7 min = ~27 min<br/>(Store REST API check Q runs in parallel: < 1 min)"]
    end
    TAG["Annotated tag vX.Y.Z (rc_run_id + 5 SHA-256s)<br/>-> release-promote.yml: verify + publish + dispatch<br/>(~2 min)"]
    POST["Post-publish: Website deploy + verify +<br/>MS Store submit (w/ pre-publish guard) (~6 min)"]
    EXT["External queues (uncontrolled)<br/>Flathub PR +19 min | WinGet/Store +51 min"]

    P0 --> CI & FP & NIX & LIN & WIN & MAC
    CI & FP & NIX & LIN & WIN & MAC --> TAG --> POST --> EXT
```

### Step-by-step comparison (estimates; 0.12.0 measured with no double-counting)

| Step | 0.12.0 measured | Decided P1 + Thin LTO + D3 (median / slow runner) | Ideas |
|---|---:|---:|---|
| 1. Request → Final commit push *(prep + preflight + bump + local checks)* | **38 min** *(7 prep + 23 CI #1 + 3 bump + 5 Nix retry)* | **~9 min** *(~3–4 min checks/bump + upfront approval)* | H, I, J, O, P |
| 2. Mid-release waiting for maintainer | **21 min** | **0 min** *(D6; note SignPath prod approval later)* | O, D6 |
| 3. Parallel wave *(critical path = macOS split + smoke)*: | **82 min** *(serial: 24 CI #2 + 51 RC + 7 smoke)* | **~27 min / ~34 min** *(Fat LTO: ≥ 33 min)* | A, C, G, K |
| — `ci.yml` (Linux/E2E + D3 Clippy-only macOS; Win skipped) | 24 min | **13 min** *(macOS Clippy-only: 8 min)* | D3 |
| — `ci.yml` Flatpak + bundle download + Linux Flatpak smoke | 9 + 18 + 2 = 29 min | **12 min** *(9 + 3)* | L, M |
| — `nix.yml` | 5 fail + 9 retry | **9 min** | H |
| — Linux RC build (`.AppImage`/`.deb`, Thin LTO) | 9 min | **~7 min** | C |
| — Windows RC build (signed `.msi`/`.exe`, Thin LTO) + smoke | 13 + 1 = 14 min | **~10 min** | C, F, L |
| — macOS RC split (`x86_64` + `aarch64` + `lipo`/`tauri bundle`, Thin LTO) + smoke | 51 + 7 = 58 min | **~27 min / ~34 min** *(~20 min build + ~7 min smoke)* | A, C, L |
| — Partner Center REST API check (`ubuntu-latest`) | 14 min | **< 1 min** *(runs in parallel during macOS smoke)* | Q |
| 4. Annotated tag push → `release-promote.yml` → GitHub public + dispatches | **60 min** *(14 PC + 46 tag build)* | **~2 min** | F |
| **Clock 1: Final commit → GitHub public** *(5× = ≤ 32:48)* | **164 min** *(21 + 82 + 60 = 163:54)* | **~29 min (~5.6×) / ~36 min slow** *(Fat LTO: ≥ 35 min)* | All |
| **Clock 2: Release requested → GitHub public** *(5× = ≤ 40:12)* | **201 min** *(38 + 21 + 82 + 60 = 201)* | **~38 min (~5.3×) / ~45 min slow** | All |
| **Clock 3: Final commit → All submissions complete** *(+ website deploy & Store upload ~6 min)* | **170 min** | **~35 min** | — |
| *External: Final commit → Flathub PR merged (+19 min)* | *184 min* | *~48 min* | — |
| *External: Final commit → WinGet & MS Store live (+51 min)* | *215 min* | *~80 min* | — |

---

## 11. Decided design (P1) & alternatives

### Decided P1 Architecture (100% GitHub-hosted)

1. **Split macOS Intel with native `tauri bundle` (`release.yml`, Idea A + C):**
   - Two parallel `macos-26-intel` jobs each run `bun run tauri build --no-bundle --target <arch>` (`aarch64-apple-darwin` and `x86_64-apple-darwin`) with `[profile.release] lto = "thin"` (after Trial 2 passes) and upload their binaries.
   - A `bundle-macos-universal` join job downloads both binaries, runs `lipo -create` into `target/universal-apple-darwin/release/mini-diarium`, runs `chmod +x` (artifacts drop executable bits, matching `ci.yml:748`), runs **`bun run tauri bundle --target universal-apple-darwin`** (Tauri's built-in inside-out signing + DMG bundler — no custom `codesign`/DMG scripts), and verifies `codesign --verify --deep --strict` + `lipo -archs` inside the mounted DMG.
   - Fallback option (measured in Trial 4): single-job Cargo multi-`--target` (`tauri build --no-bundle --target aarch64-apple-darwin -- --target x86_64-apple-darwin`, then `lipo` + `tauri bundle`, ~26 min estimate).
   - No release build cache (Idea D rejected — 7-day GitHub eviction vs 9–16 day release intervals).
2. **One-step Strict Promote-on-tag (`release-promote.yml`, Idea F + G):**
   - `release.yml` (`workflow_dispatch` on `master`) builds RC installers named with `package.json` version (`Mini-Diarium-X.Y.Z-*`) and signs Windows during the RC build (`sign_windows=true`, 2 SignPath requests). Unsigned Windows RC builds use a distinct artifact name (e.g., `release-artifacts-windows-unsigned`) so they can never be promoted.
   - Pushing annotated tag `vX.Y.Z` — whose tag message permanently records `rc_run_id` and the 5 verified SHA-256 digests — triggers **`release-promote.yml`** directly (~1–2 min).
   - `release-promote.yml` verifies via the GitHub API that `rc_run_id` belongs to `Release` (`release.yml`), ran on `master`, succeeded, and has `head_sha == tag commit`; downloads all 5 installers + checksums, verifies `sha256sum -c` against the tag's recorded digests, downloads `frontend-sizes` from `rc_run_id` (`release.yml:475`), creates the draft with all assets, flips `--draft=false`, and dispatches WinGet, Homebrew, Flathub, MS Store (passing `rc_run_id`, preserving `Build Release (windows)` at `msstore-publish.yml:131`), and Benchmarks. **No untested full-build fallback.**
   - Recovery: `release-promote.yml` also accepts `workflow_dispatch` with a `tag` input from `master` (since re-running a tag run reuses the old commit).
3. **Lean release-commit CI (`ci.yml`, D3):**
   - In `changes`, match the commit message (read via env var) against exact `^chore\(release\): [0-9]+\.[0-9]+\.[0-9]+$` (avoids matching `chore(release): clear latest changelog…`).
   - On matching release commits, `build-other` runs Clippy-only (~8 min) on macOS and skips the duplicate Windows build (~12 min), keeping concurrent jobs safely under GitHub Free's 20-job / 5-macOS limit.
4. **Nix `importNpmLock` (`nix/package.nix`, Idea H):** Replace `npmDepsHash` with `npmDeps = importNpmLock { npmRoot = ...; }; npmConfigHook = importNpmLock.npmConfigHook;` (keeping `npmFlags = [ "--legacy-peer-deps" ]`). Update `nix.yml`, `.agents/skills/sync-lockfiles/SKILL.md`, and retire `scripts/release-nix-hash.mjs`.
5. **Single-commit preflight, fast smoke tests & REST API Store guard (Ideas I, J, K, L, M, N, O, P, Q):**
   - Daily `cargo audit` workflow (J); relax `release-preflight.mjs:25,29` and move `latest-changelog.md` validation into preflight (I, L3); no pushes to `master` during the parallel wave (L1).
   - `ci.yml:677` Flatpak `build-bundle: ${{ github.ref == 'refs/heads/master' }}` with explicit `artifact-name` (M); commit reusable smoke scripts starting with **macOS first** (L).
   - Partner Center REST API check on `ubuntu-latest` (< 1 min, `GET .../applications/{id}` + `jq`-filtered published submission, run during macOS smoke test) + same pending-submission guard inside `msstore-publish.yml` right before `msstore publish` (Q); retain browser fallback.
   - Conditional upfront approval at P0 with strict invalidation rules (O, D6); note SignPath Foundation manual approval when `release-signing` goes live (TODO-0109).

### Stress test (P1)

1. *Intel runner queue spikes (+5–6 min, seen twice in 24 recent jobs)* → visible in Actions queue timer → Clock 1 stretches to ~36 min (clean release, just misses 5× on that run).
2. *One split macOS half fails transiently* → click "Re-run failed jobs" in the same RC run → reuses the passing half without rebuilding Windows/Linux or spending extra SignPath requests.
3. *`release-promote.yml` fails before `--draft=false`* → fix workflow on `master` and dispatch `release-promote.yml` with `tag=vX.Y.Z` (permitted while release is unpublished).

### Archived / Not chosen & Screened out

| Option | Status & reason |
|---|---|
| **P2: Hybrid GH + clean local M1 Pro macOS build (`B-local`)** | **Not chosen (D1 = P1):** Would hit ~18–21 min, but maintainer prefers 100% GitHub-hosted builds and keeping `installed-app-tests` Rule 1 unchanged; revisit only if an older battery-less Intel Mac is revived. |
| **Idea D: Release build cache** | **Rejected (M2):** 7-day GitHub cache eviction vs 9–16 day release intervals means caches rarely hit while adding provenance and 10 GiB quota risk. |
| **Self-hosted GitHub Actions runner on public repo (bare Idea B)** | **Screened out (fails R2):** Public personal repos lack Org runner-group workflow restrictions; labels are not a security boundary. |
| **GitHub Larger Runners (`macos_xl` M2 Pro, $0.102/min)** | **Screened out (fails R4 / availability):** Requires paid GitHub Team/Enterprise Organization plan, billed per minute even on public repos. |

---

## 12. Plan seeds (ready for `manual-planning` TODO-0218 plan)

- **Milestone 0 — Feasibility trials (Trials 2 and 4 gate the 5× result):**
  1. *Trial 1 — Nix `importNpmLock` (H):* Run `nix build .#default --no-link` on a test branch with `importNpmLock` + `--legacy-peer-deps` → **pass** when build succeeds without `npmDepsHash`.
  2. *Trial 2 — Controlled Thin LTO (C / D4):* Build the same commit separately with `lto = true` and `lto = "thin"` (bypassing `benchmark-pair.mjs:107-108`) → **pass** when binary size delta < 5%, benchmark regression < 5%, and build-time saving is recorded.
  3. *Trial 3 — Partner Center REST API check (Q):* Run the `ubuntu-latest` REST check against a clean state AND a known web-created draft → **pass** when output prints only pending state + live package version (no upload URL) and detects the web draft in < 1 min.
  4. *Trial 4 — Split macOS Intel + native `tauri bundle` (A / D1):* Test the 2-half + `lipo` + `tauri bundle --target universal-apple-darwin` job on `macos-26-intel` (and optionally time Cargo's multi-`--target` single-job fallback) → **pass** when `codesign --verify --deep --strict` succeeds, `lipo -archs` inside mounted DMG shows `x86_64 arm64`, app launches on Apple Silicon, and total wall time is ≤ 22 min (supporting ~29 min Clock 1).
- **Waves (implementation order):**
  1. **Wave 1 (independent quick wins):** Nix `importNpmLock` + `sync-lockfiles`/`nix.yml`/`release-nix-hash.mjs` cleanup (H); daily `cargo audit` (J); `ci.yml:677` Flatpak `build-bundle: true` on `master` + explicit `artifact-name` (M); `ubuntu-latest` Partner Center REST check + `msstore-publish.yml` pre-publish guard (Q); Thin LTO + `benchmark-pair.mjs:107-108` update after Trial 2 passes (C).
  2. **Wave 2 (core P1 pipeline):** `release.yml` split macOS Intel (`--no-bundle` halves + `lipo`/`chmod +x`/`tauri bundle` join, signed vs unsigned Windows artifact names, remove tag-push build) + new `release-promote.yml` (tag-push + `workflow_dispatch` recovery, strict API/SHA-256 verification, `frontend-sizes` from `rc_run_id`) (A, F, G); `ci.yml` exact release-commit detection (`^chore\(release\): [0-9]+\.[0-9]+\.[0-9]+$`) for Clippy-only macOS + skip duplicate Windows build (D3).
  3. **Wave 3 (runbooks, scripts & docs):** Relax `release-preflight.mjs:25,29`, move `latest-changelog.md` check into preflight, and update preflight tests (I, L3); commit reusable smoke scripts (**macOS first**, then Windows/Linux) + valid fixture image (L); update `release/ENTRY.md` (D6 upfront approval, no push to `master` during wave, permitted unpublished promotion retry at line 62, future SignPath prod approval note), `installed-app-tests/ENTRY.md` (quick-smoke tier; Rule 1 unchanged), `docs/releasing/RELEASING.md:597-601`, and decision records superseding DEC-016 and DEC-024 (O, N, P, L4).
- **Rollback:** `release.yml` keeps the single-job universal fallback option; reverting `nix/package.nix` restores `npmDepsHash` in one commit; `release-promote.yml` fails closed without publishing.

## 13. Review disposition

- **Pass 1:** `gpt-6.3-astra` (read-only, 2026-12-28). Verdict: **revise** (15 findings — all accepted into v3).
- **Pass 2:** `claude-opus-5-6` (read-only, 2026-12-28). Verdict: **revise** (1 High, 7 Medium, 7 Low — all accepted into v4).
- **Pass 3 (final):** `claude-opus-5-6` (read-only, 2026-12-28). Verdict: **revise** (2 High, 6 Medium, 4 Low — all accepted and folded into v6; **0 High findings remain open**).

| ID | Pass / Severity | Finding | Decision | Change |
|---|---|---|---|---|
| P1–P2 | P1–P2 / High–Low | Provenance, Store race, baseline arithmetic, Apple TN2206, R `--no-net`, D6, exact line refs | Accept (v3–v4) | Folded into v3–v4; P2-only mechanics retired in v6 after D1 = P1. |
| H1 | P3 / High | P1 does not need custom `codesign` or DMG scripts — Tauri CLI 2.13.1 has `tauri bundle --target universal-apple-darwin` with native inside-out signing | Accept (v6) | Replaced custom signing/DMG assembly with `tauri build --no-bundle` halves + `lipo -create` + `chmod +x` + `bun run tauri bundle --target universal-apple-darwin` (§9 A, §11, §12). |
| H2 | P3 / High | v5 still recommended P2 and kept P2-only mechanics (`platforms`, local DMG upload, stale D6 wording) | Accept (v6) | Rewrote Summary, Comparison, Decided architecture, §10, §11, and §12 cleanly for P1; archived P2. |
| M1 | P3 / Medium | Two-step promotion unnecessary under P1 (no local DMG upload) | Accept (v6) | Simplified to one-step `release-promote.yml` on tag push (tag message holds `rc_run_id` + 5 SHA-256s) + `workflow_dispatch` recovery; dropped `release-manifest.json`/`rc_run_attempt`; separated unsigned Windows artifact name (§9 F, §11). |
| M2 | P3 / Medium | Reject Idea D (release cache): 7-day GitHub eviction vs 9–16 day release gaps | Accept (v6) | Rejected Idea D, removed `clean_build` and cache-pruning work (§9 D, §11). |
| M3 | P3 / Medium | P1 hits 5× median (~29 min) only with Thin LTO; `3152c2e4` logs show 10:35 fat vs 5:10 thin | Accept (v6) | Recorded R1 as median target under P1, cited `3152c2e4` LTO numbers, flagged Trial 2 & Trial 4 as 5× gates (§Assumptions, §9 C, §10, §12). |
| M4 | P3 / Medium | SignPath Foundation terms require manual approval for production releases (default timeout 600 s) | Accept (v6) | Documented in §Assumptions, D2, D6, and Wave 3 (`TODO-0109` cutover). |
| M5 | P3 / Medium | Store check faster via REST API on `ubuntu-latest` (< 1 min, no upload URL) in parallel during macOS smoke + guard inside `msstore-publish.yml` | Accept (v6) | Replaced Windows `msstore` workflow with `ubuntu-latest` REST API check + pre-publish guard in `msstore-publish.yml` (§9 Q, §10, §11, §12). |
| M6 | P3 / Medium | D3 needs exact commit-message trigger (avoid matching cleanup commits) and should skip duplicate CI Windows build | Accept (v6) | Specified `^chore\(release\): [0-9]+\.[0-9]+\.[0-9]+$` via env var + skip CI Windows build on release commits (§D3, §10, §11, §12). |
| L1–L4 | P3 / Low | No `master` push during wave (`ci.yml:14`); Free-plan 20-job/5-macOS limit; move changelog check to preflight; add `RELEASING.md:597-601`, preflight tests, and DEC-016/DEC-024 superseding records | Accept (v6) | All 4 folded into §9 G/I, §11, and §12 Wave 3; prioritized macOS smoke script first. |

## Sources

- `docs/explorations/2026-12-28-release-process-feedback.md` — measured 0.12.0 & 0.11.0 release timelines and job logs (revalidated 2026-12-28)
- `.github/workflows/release.yml`, `ci.yml`, `nix.yml`, `flathub-publish.yml`, `msstore-publish.yml`, `macos-capacity.yml` — workflow structure, `ci.yml:14,571,677,748`, `msstore-publish.yml:131`, `release.yml:475`, and live runs `52306883985`, `52336888320`, `33190184892`, `52306079652` (checked 2026-12-28)
- `Cargo.toml`, `src-tauri/tauri.conf.json:37`, `nix/package.nix`, `scripts/release-preflight.mjs:25,29`, `scripts/benchmark-pair.mjs:107-108`, `bump-version.ps1`, `.agents/skills/runbooks/skills/release/ENTRY.md:62`, `docs/releasing/RELEASING.md:597-601` (checked 2026-12-28)
- Tauri CLI 2.13.1 source (`tauri-apps/tauri`: `bundle.rs`, `desktop.rs#L168`, `app.rs`) — `tauri bundle --target universal-apple-darwin` & built-in inside-out signing (checked 2026-12-28)
- Nixpkgs manual & pinned `importNpmLock` (`331800de`, `nixos.org`) — `buildNpmPackage` + `importNpmLock` + `--legacy-peer-deps` support (checked 2026-12-28)
- GitHub Actions docs (`docs.github.com`) — 7-day cache eviction, Free-plan concurrency limits (20 jobs / 5 macOS), tag re-run commit behavior, self-hosted runner security, and larger runner pricing (checked 2026-12-28)
- SignPath Foundation terms (`signpath.org/terms.html`) & pinned `github-action-submit-signing-request` (`f6fab669`) — manual release approval & 600 s default timeout (checked 2026-12-28)
- Partner Center REST API docs (`learn.microsoft.com`: `get-an-app`) & `microsoft/msstore-cli` (`4312032d`) — pending/published submission IDs without upload URL (checked 2026-12-28)
- `flatpak/flatpak-github-actions` (`79327416`) & `flathub-infra/flatpak-builder-lint` (`58edc9bd`) — `upload-artifact` default `true`, `--no-net` metainfo lint (checked 2026-12-28)
