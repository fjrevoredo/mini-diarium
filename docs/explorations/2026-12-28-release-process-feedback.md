# Exploration: Release process feedback from 0.12.0

- Status: data collected and checked (2026-12-28). The ideas are not analysed yet: TODO-0218
- Question: How do we make the release simpler, and how do we cut the time from the last commit to "available in all main channels"?
- Main channels: GitHub, website, Homebrew, Flathub, WinGet, Microsoft Store

## How to read this

- All times are UTC, on 2026-12-28 if there is no date.
- **Measured** values come from the GitHub Actions API and job logs, Git, the pull requests, and the log of the agent session that made the release.
- **Estimates** and **ideas** are marked. No idea is tested.
- Main runs: CI `52306883985`, test installers `52314908758`, release `52327810967`, and the 0.11.0 release `51993028239`.

## 1. Result

| From                        | To                                               | Time                      |
| --------------------------- | ------------------------------------------------ | ------------------------- |
| Release requested (13:02)   | Public on GitHub (16:23:54)                      | 3 h 21 min                |
| Final commit pushed (13:40) | Tag pushed (15:37:36)                            | 1 h 58 min                |
| Tag                         | Public on GitHub                                 | 46 min                    |
| Final commit                | Public on GitHub                                 | **2 h 44 min**            |
| Final commit                | Flathub PR merged, our last step (16:43:48)      | 3 h 4 min                 |
| Final commit                | WinGet (17:13:27) and Microsoft Store (17:14:43) | **3 h 35 min**            |
| Final commit                | Flathub shows 0.12.0                             | Open: not public at 17:22 |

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
| 17:13:27       | WinGet PR merged                                                     |                                                                          |
| 17:14:43       | Microsoft Store shows 0.12.0                                         | Checked every 2.5 min                                                    |
| Open           | Flathub shows 0.12.0                                                 |                                                                          |

## 4. Comparison with earlier releases (measured)

### Time from the tag to each channel

| Channel           | 0.11.0       | 0.12.0 |
| ----------------- | ------------ | ------ |
| GitHub            | 43 min       | 46 min |
| Homebrew          | 43 min       | 47 min |
| Website           | Not measured | 48 min |
| Flathub PR merged | 78 min       | 66 min |
| WinGet PR merged  | 92 min       | 96 min |
| Microsoft Store   | Not measured | 97 min |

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

| Channel                               | Measured                                                                                 |
| ------------------------------------- | ---------------------------------------------------------------------------------------- |
| WinGet, PR to merge                   | 47 min to 5 h 28 min in the last seven releases. 0.12.0: 49 min                          |
| Flathub, PR to merge                  | 17 to 35 min in the last four releases. 0.12.0: 19 min. The publication comes after that |
| Microsoft Store, submission to public | About 45 min for 0.12.0. No other data                                                   |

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

| Step                                             | 0.12.0                  | Possible                            | With                 |
| ------------------------------------------------ | ----------------------- | ----------------------------------- | -------------------- |
| CI rounds before the tag                         | 2 complete, 1 cancelled | 1                                   | H, I                 |
| Final commit to tested installers on all systems | 1 h 42 min              | About 1 h. About 40 min with idea A | G, L, then A, B or E |
| Checks between the tests and the tag             | 15 min                  | 1 to 2 min                          | O, Q                 |
| Tag to GitHub                                    | 46 min                  | A few minutes                       | F                    |
| **Final commit to GitHub**                       | **2 h 44 min**          | **45 to 70 min**                    | All of the above     |
| GitHub to the last channel                       | 51 min, without Flathub | About the same                      | R and S can help     |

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

- The time when Flathub shows 0.12.0.
- Microsoft Store and Flathub publication times of earlier releases. One release is not enough for a trend.
- The effect of thin LTO on the released app.
- Two Intel runs of the same workflow differ by up to 15 min (29 to 44 min). The cause is not known, so one measurement cannot prove a gain.

## Related documents

- [Pipeline optimization proposal](2026-12-13-pipeline-optimization-proposal.md), and the [decisions](../archive/2026-12-13-pipeline-optimization-decisions.md) of the finished plan
- [Release automation](2026-11-15-release-automation.md)
- [Release runbook](../../.agents/skills/runbooks/skills/release/ENTRY.md)
