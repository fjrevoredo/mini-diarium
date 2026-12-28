# User survey and anonymous feedback

## Metadata

- Plan Status: IN PROGRESS
- Plan Format: manual-planning v2.1.1
- Template: simple
- Tracking: tracked

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
Written by `plan-status.py resume`; do not edit by hand. Restart prompt: "Continue <plan> from
its Resume block". Stop: done | ask | gate | question | context | limit.
-->

- Updated: 2026-12-28 17:12 UTC
- State: Tasks 1-8 done; the survey is public and announced
- Green / Red: not recorded
- Next runnable: 9
- Live environment: none
- Next IDs: Task 11; DEC-002
- Risks: none
- Stop: ask — Task 9: cleanup

## Context For A Clean Session

- Repository: `D:\Repos\mini-diarium`, branch `master`. Work happens in the worktree `D:\Repos\fenmark-survey`, branch `feat/user-survey`, from `origin/master`.
- Why: Fenmark has no tracking, so the maintainer does not know what users think. The research, the form tool comparison and the decisions are in `docs/explorations/2026-12-28-privacy-friendly-user-feedback.md`.
- Stack: SolidJS + Tauri v2 app; static website (plain HTML, Nginx, deployed by Coolify). Tools: Bun and Node (`package.json`). Guides: `src/AGENTS.md`, `website/AGENTS.md`.
- Exact commands:
  - Test: `bun run test:run`, `bun run test:scripts`
  - Lint: `bun run lint`, `bun run type-check`, `bun run validate:locales`
  - Build: `bun run build`, `bun run website:build-static` (rewrites generated files under `website/`)

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Survey form | Live and not announced: `https://cryptpad.fr/form/#/2/form/view/vckKeIg2xXGpYL0AC-hdZ9nOXydWILHA9Bi57nQVNZI/`. 7 questions, a closing comment, an optional e-mail address. Its intro names CryptPad and gives `minidiarium@gmail.com` | Opened without an account on 2026-12-28 |
| Form account | CryptPad user `fenmark`; 1Password item `fenmark-cryptpad-login`, vault "Agent Automation"; no password reset | Sign-in on 2026-12-28 |
| Feedback dialog | Three options, no anonymous one | `src/components/overlays/FeedbackOverlay.tsx:42` |
| Dialog addresses | One constant for each channel | `src/lib/feedback-links.ts:6` |
| Notification feed | A file in the app package; entries older than 90 days become read | `src/state/notifications.ts`, `STALE_DAYS` |
| Focus-loss lock on notification links | Fixed (TODO-0216) | `git show 61b277d0 -- src/components/overlays/NotificationsOverlay.tsx` |
| Privacy page | Describes the click count, server log and newsletter; no survey | `website/privacy/index.html`, section "Website and newsletter" |
| Website pages | Manual pages have an entry with an `updated` date | `scripts/generate-website-blog.mjs:117` |
| Short addresses | Nginx redirects `/yt`, `/x` and others with 302 | `website/nginx.conf`, "Short addresses for the channel profiles" |

### Hard constraints

1. Do not work in the main checkout and do not touch its uncommitted changes. They include export filter work in the same locale files and `CHANGELOG.md`, and would mix with this change or be lost.
2. Put no version, system, language or identifier in the links. A user-specific link breaks the anonymity that the form promises.
3. The app opens links only through `openUrlSuppressingFocusLoss`, and makes no request itself. A direct `openUrl` can lock the journal, and a request breaks a non-negotiable in `PHILOSOPHY.md`.
4. The privacy text goes live before or together with the first public link. The privacy page promises this for material changes.
5. Never print the CryptPad password or an author (edit) link. An author link gives access to all answers.
6. Do not promise that features stay free forever. The maintainer asked not to oversell (2026-12-28).
7. Do not say that CryptPad cannot see an IP address. Its [privacy policy](https://cryptpad.fr/pad/#/2/pad/view/GcNjAWmK6YDB3EO2IipRZ0fUe89j43Ryqeb4fjkjehE/) (2023-12-19) says that it has access to the address and stores only the first 3 numbers of it. Quote no more than this.

## Goal

The next release tells users about the survey one time, and gives them a permanent way to send anonymous feedback. The website explains both, and the privacy page describes the data.

## Scope

- A second, permanent CryptPad form for anonymous feedback.
- One new page, `fenmark.app/feedback/`, with the survey and the permanent form. `fenmark.app/survey` redirects to it.
- Privacy page text, with e-mail address retention.
- A fourth option in the Feedback dialog, in all 10 languages.
- One `announcement` notification, a newsletter text and a GitHub Discussions text.

## Non-Goals

- No popup, reminder, telemetry or count of survey clicks.
- No translation of the survey or the notification.
- No new item in the website navigation or footer.
- No analysis of the results. Task 7 creates a TODO for that.

## Assumptions

Approval of this plan accepts these defaults:

- The survey closes 6 weeks after the release date.
- Survey e-mail addresses are deleted at most 3 months after the survey closes. In the permanent form, an address is deleted at most 3 months after the last contact.
- One page for both forms, because one page is easier to keep correct. After the survey closes, old app versions still open a working page.

## Open Questions

None.

## Tasks

### Task 1: Create the permanent feedback form

- Status: COMPLETED
- Depends On: none
- Objective: An anonymous form "Fenmark feedback" exists in the CryptPad account `fenmark`.
- Steps:
  1. Create the form with: an intro, one text field "What do you want to tell us?", and an optional e-mail address.
  2. Use the assurance and e-mail text of the survey intro. Add that we can reply only if the user leaves an address, and that security problems go to `SECURITY.md` and not to this form.
  3. Set "Anonymize responses", allow guests, and set no closing date.
  4. Record the public link in this task.
- Validation: A test answer sent without an account shows in the author view. Delete it; the counter shows 0.
- Notes: CryptPad shows a donation request to the author; select "Don't show again" before you click in the form.
  Result: public link https://cryptpad.fr/form/#/2/form/view/WS-bJ35nk8ouCubbJOwxR44+Ir4SWXgV2l4eUXy0YiI/ ; anonymized, open, no closing date; test answer deleted, counter 0.

### Task 2: Add the feedback page and the survey address

- Status: COMPLETED
- Depends On: 1
- Objective: `/feedback/` shows both forms, and `/survey` goes there.
- Steps:
  1. Create `website/feedback/index.html` from `website/newsletter/index.html`: same navigation, footer, e-mail guard and stylesheet.
  2. Survey section first: what it asks, about 2 minutes, closing date, who hosts it, link. Then the permanent form, the e-mail address and a link to `/privacy/`.
  3. Mark the survey section with a comment that gives the text for after the closing date ("The survey is closed. Thank you.").
  4. In `website/nginx.conf`, add an exact 302 redirect for `/survey` and `/survey/` to `/feedback/`, with the same headers as the channel addresses.
  5. Add the page to `STATIC_PAGES` (`scripts/generate-website-blog.mjs:117`) and to the manual page list in `website/AGENTS.md`.
  6. Add a script test `scripts/website-feedback-page.test.mjs`: the page has both form links, no link has a query string, and the Nginx redirect exists.
  7. Run `bun run website:build-static`.
- Validation: The new test fails before steps 1 and 4 and passes after. `bun run test:scripts` passes. `website/sitemap.xml` contains `/feedback/`. Look at the page at 390 px and 1280 px.
- Notes: Docker Desktop needs the maintainer's approval. Without it, the live redirect is checked in Task 8.
  Result: test failed 3/3 before, passes 3/3 after; no overflow at 390 and 1280 px; `/survey` and `/survey/` give 302 to `/feedback/` in the website container (2026-12-28).

### Task 3: Update the privacy page

- Status: COMPLETED
- Depends On: none
- Objective: The privacy page describes the survey and the permanent form.
- Steps:
  1. In `website/privacy/index.html`, add a section "Survey and feedback form" after "Website and newsletter": voluntary, separate from the app, hosted by CryptPad, encrypted in the browser, CryptPad can see the IP address and we do not get it, we get the answers and the time that they were sent, why we ask for an e-mail address, and when we delete it (see Assumptions).
  2. In "Your rights", add the survey and feedback answers. Say that we can find an answer only if it has an e-mail address.
  3. Change "Last updated" and the `updated` date in `STATIC_PAGES`.
  4. Run `bun run website:build-static`.
- Validation: Compare each statement with the live form settings. The two dates are equal.
- Notes: The maintainer reads this text before release (Project Gates).

### Task 4: Add the anonymous option to the Feedback dialog

- Status: COMPLETED
- Depends On: none
- Objective: The dialog has a fourth option that opens `https://fenmark.app/feedback/`.
- Steps:
  1. Add `ANONYMOUS_FEEDBACK_URL` to `src/lib/feedback-links.ts`.
  2. Add the option `feedback-anonymous` to `src/components/overlays/FeedbackOverlay.tsx:42`, with a label and a hint.
  3. Add the two texts to `src/i18n/locales/en.ts:1008` and to the 9 JSON locales. English: "Send anonymous feedback" and "Opens a form on our website. No account or e-mail address needed."
  4. Add a case for `feedback-anonymous` to the table test in `FeedbackOverlay.test.tsx`, and a test in `feedback-links.test.ts` that the address has no query string.
  5. Add the test ID to `src/AGENTS.md`.
- Validation: The new tests fail before the change and pass after. `bun run validate:locales`, `bun run type-check` and `bun run lint` pass. Look at the dialog in the real app at the minimum window size.
- Notes: `feedback.privacyNote` stays true: the app sends nothing.
  Result: new tests failed before and pass after; `bun run pre-commit` 17/17; in the sandbox app at 600x400 all options and Close are reachable, and the opener got exactly `https://fenmark.app/feedback/`.

### Task 5: Update the user docs and the changelog

- Status: COMPLETED
- Depends On: 2, 4
- Objective: The docs and `CHANGELOG.md` describe the new option.
- Steps:
  1. In `website/docs-src/00-getting-started.md:57`, change "three choices" to four and describe the new one. Change the `updated` date.
  2. Add an entry under "Added" in the Unreleased part of `CHANGELOG.md`.
  3. Run `bun run website:build-static`.
- Validation: `grep -rn "three choices" website/docs website/docs-src website/llms-full.txt` finds nothing (exit 1 is the pass).
- Notes: None.

### Task 6: Check the forms for accessibility

- Status: COMPLETED
- Depends On: 1
- Objective: A person can complete both forms with the keyboard only, and each field has a name for a screen reader.
- Steps:
  1. Send a test answer in each form with the keyboard only.
  2. Read the accessibility tree and record each field without a name.
  3. Delete the test answers.
- Validation: Both answers arrive, and both counters show 0 at the end.
- Notes: This is not a test with a real screen reader. If a field has no name, the e-mail address on the page is the alternative; record it on the page.
  Result: both forms sent with the keyboard only; each field is in a group named by its question; both counters show 0.

### Task 7: Prepare the release day changes

- Status: COMPLETED
- Depends On: 2, 3, 4, 5, 6
- Objective: The release contains the notification and the correct closing date.
- Steps:
  1. Start only when the maintainer asks for a release (Project Gates).
  2. Set the closing date in the CryptPad survey settings and on `/feedback/`.
  3. Add one entry to `public/notifications.json`: `type` `announcement`, the release version and date, `linkUrl` `https://fenmark.app/survey`, `linkLabel` "Open the survey". Do not put the closing date in it, because an installed notification cannot change.
  4. Use the `todo-manager` skill to add a TODO: close the survey, change the page, publish the results, delete the e-mail addresses.
  5. Continue with the release runbook, which adds its own release entry.
- Validation: The JSON is valid and has unique IDs. In the real app, the entry shows and its link opens the address.
- Notes: The entry must not be older than the release, or the 90-day limit starts too early.
  Done early at the maintainer's request (2026-12-28): step 3 with provisional `version` 0.11.1 and `date` 2026-12-28, and step 4 (TODO-0217). The release is 0.12.0, and the entry has this version. The survey closes on 2027-02-09 at 23:59 CET; the public form and `/feedback/` show the date.
  Result: released with 0.12.0 on 2026-12-28. In the installed app on Windows, Linux and macOS, the survey is the first notification and its link has the correct address.

### Task 8: Publish and announce

- Status: COMPLETED
- Depends On: 7
- Objective: The survey is public in all agreed channels.
- Steps:
  1. After the release runbook deploys the website, open `/survey`, `/feedback/` and `/privacy/` on fenmark.app.
  2. Write a newsletter text and a GitHub Discussions text. Show both to the maintainer.
  3. Publish each text only after the maintainer approves it.
- Validation: `/survey` returns 302 to `/feedback/`, and both form links open without an account.
- Notes: Between the public release and the deploy, the link in the new app returns 404. The runbook deploys immediately after it verifies the release.
  Result: `/survey` gives 302 to `/feedback/` on fenmark.app, and `/feedback/` and `/privacy/` show the new text (2026-12-28). The survey is announced in [GitHub Discussions](https://github.com/fjrevoredo/mini-diarium/discussions/468). The newsletter "What do you think of Fenmark?" went to 16 subscribers.

### Task 9: Cleanup Intermediate Artifacts

- Status: TO BE DONE
- Depends On: 8
- Objective: Remove artifacts created only to support implementation.
- Steps:
  1. Delete browser profiles that are signed in to CryptPad, helper scripts, screenshots and files with an author link.
  2. Examine the worktree for other temporary files.
  3. Update the status of the exploration document.
- Validation: `git status --porcelain` in the worktree shows only intended changes.
- Notes: Do not remove user files or unrelated changes.

### Task 10: Final Verification

- Status: TO BE DONE
- Depends On: 9
- Objective: Validate the integrated change after cleanup.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Do the check in `## Final Verification`.
- Validation: All checks pass.
- Notes: None.

## Project Gates

- The maintainer approves the privacy text (Task 3) before release. Approved on 2026-12-28.
- Commit and push only when the maintainer asks. One logical change for each commit; no agent attribution.
- A release needs an explicit request (`AGENTS.md`, Workflow 7).
- The maintainer approves each public announcement (Task 8).
- Finish with `docs/best-practices/POST_TASK_BEST_PRACTICES.md`.

## Pre-flight Checks

- [ ] `bun run pre-commit`
- [ ] `bun run build`
- [ ] `bun run diagrams:check`
- [ ] `bun run website:build-static` makes no new changes

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what this plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

<!--
This section is present in small plans too. The trigger for needing it is deviation volume, which
is unknowable when the plan is written, and four lines per entry does not bloat a small plan.
Once it passes ~10 entries, move it to a companion `YYYY-MM-DD-<name>-decisions.md` and leave a
pointer here. `check-plan.py` warns (`W005`) at that threshold.
-->

None yet.

### DEC-001 — Add the notification before the release

- Date: 2026-12-28
- Task: 7
- Decision: Add the survey notification and TODO-0217 now, with a provisional version and date
- Rationale: Maintainer request. The feed is inside the app package, so users see it only after the next release

## Final Verification

In the released app: open the notification, follow the link to `/feedback/`, and open the survey. Then open **Send feedback**, select the anonymous option, and open the permanent form. Neither link contains data about the user.

## Approval Gate

Approved by the maintainer on 2026-12-28.

<!--
Once approval is given, replace the sentence above with the record:
`Approved by <who> on <date>.`
Leaving the boilerplate in place after approval trips `W002`.
-->

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python3 scripts/check-plan.py <this-file>
W001 warning 0: Tracking says tracked but git does not track this file
0 error(s), 1 warning(s)
```

Run: 2026-12-28. W001 is acceptable: this repository commits its plans, and this file waits for a commit request.

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan>
  resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
