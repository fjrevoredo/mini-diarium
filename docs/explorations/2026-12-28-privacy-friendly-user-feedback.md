# Exploration: Privacy-friendly user feedback

- Status: v2, draft (2026-12-28)
- Question: How can Fenmark get more feedback from users without tracking, and is a one-off survey in the in-app notifications a good first step?
- Started from: the maintainer's idea of a one-off survey, published through the in-app notifications.

## Resume here

- Where we stopped: D1 to D5 are decided. F6 is fixed on `master` (`61b277d0`, TODO-0216). The app and website parts are not implemented.
- Open decisions: none.
- The final form exists in the CryptPad account `fenmark` and is not announced. [Public link](https://cryptpad.fr/form/#/2/form/view/vckKeIg2xXGpYL0AC-hdZ9nOXydWILHA9Bi57nQVNZI/). Login: 1Password item `fenmark-cryptpad-login`, vault "Agent Automation". CryptPad cannot reset the password.
- Next step: approve and execute the [plan](../plans/2026-12-28-user-survey-and-anonymous-feedback-plan.md).

## Scope and assumptions

- Intent (maintainer, 2026-12-28): a general picture. What do people like and dislike, are they willing to donate, do they want paid extras? The stores show thousands of installs, but only a few people write, mostly by e-mail.
- Also: learn who the users are and what they need, because the app sends no data.
- In scope: channels, form hosting, timing, privacy rules. Out of scope: telemetry of any type, also opt-in (non-negotiable in `PHILOSOPHY.md`).
- Assumptions:
  - The survey is in English. Answers in any language are accepted. Notifications are in English only today, so this adds no new gap.
  - The response rate is low, possibly 1% or less. This is a guess: no earlier survey exists to compare with.

## Summary

The idea is good and agrees with the no-network rule, because the app only gives a link to the system browser. Three facts change its design:

1. The notification feed is inside the app package. A survey reaches only users who install the next release, and the link in that release can never change.
2. The feedback channels in the app today need a GitHub account or show the user's e-mail address. There is no anonymous channel.
3. A link in the notification can lock the journal, when lock on focus loss is on.

Recommendation: a one-off survey behind a stable address on fenmark.app, and a permanent "anonymous feedback" option in the Feedback dialog.

## Findings

- **F1. The feed is static.** `loadNotifications()` reads `/notifications.json` from the app package (`src/state/notifications.ts`). 0.11.0 shipped on 2026-12-26, so the survey must wait for the next release. The website, the newsletter and GitHub do not have to wait.
- **F2. The feed is quiet.** The user sees only a number on the bell, and must open the list. Entries are marked as read after 90 days, but stay in the list. Release notes and announcements use the same list.
- **F3. No anonymous channel exists.** The Feedback dialog has two GitHub forms and one `mailto:` link (`src/components/overlays/FeedbackOverlay.tsx`). People who select a private diary are possibly the least likely to use them.
- **F4. Current volume is low.** On 2026-12-28, GitHub had issues from 34 different accounts (maintainer and bots possibly included) and 8 discussions.
- **F5. The reachable group is some hundreds to some thousands.** Recent GitHub releases have about 290 to 770 downloads each. Flathub reports 391 installs in the last month. Downloads are not users: updates, package managers and bots are included. Microsoft Store numbers are not included (they need the maintainer's Partner Center access).
- **F6. Notification links do not use the focus-loss guard.** `NotificationsOverlay.tsx` and `NotificationDetailDialog.tsx` call `openUrl` directly. The Feedback, Support and Plugins screens use `openUrlSuppressingFocusLoss`. With `autoLockOnFocusLoss` on (default: off), the browser takes the focus and the journal can lock. Found by code reading, not reproduced.
- **F7. The privacy page must change first.** `website/privacy/index.html` describes the click count, server log and newsletter. A survey is new data collection, so it must be described there before it starts.

## Options compared

### Channels

| Option | Reaches | Anonymous | Effort | Main weakness |
|---|---|---|---|---|
| Status quo | People with a GitHub account or who send e-mail | No | None | Few and vocal users |
| A. One-off survey in the notifications | Users who update and open the bell | Yes, with the correct form | Small | One snapshot; waits for a release |
| B. Permanent anonymous form in the Feedback dialog | Users who have something to say at that moment | Yes | Small, plus text in all locales | No reply is possible, unless the user leaves an address |
| C. Survey on the website, newsletter and GitHub | Readers of these channels | Yes | Small | Not only users of the app |
| D. Short interviews (offered at the end of A) | 5 to 10 volunteers | No, by choice | Maintainer's time | Small group, but the deepest answers |

A, B and C can use the same form tool. They support each other.

### Form tool

Limits and prices checked on 2026-12-28.

| Tool | Who can read answers | Free limit | Good | Bad |
|---|---|---|---|---|
| **CryptPad Forms** | Only the maintainer (end-to-end encrypted, vendor statement) | No response limit found in the pages that we read | Open source, no respondent account, anonymize option, closing date | Plainer look, needs JavaScript, a guest can answer again |
| **Tally** | The vendor also | Unlimited responses, fair use | Easiest to use, best look | Closed source. Its form builder offers the respondent's IP address as a field; storage time not confirmed |
| **Formbricks Cloud** | The vendor also | 100 responses a month | Open source, data in Frankfurt | The limit is a risk for a survey with a peak; next plan is $79 a month |
| **LimeSurvey Cloud** | The vendor also | 25 responses a month | Strongest survey functions | The site locks at the limit; paid from about 29 € a month |
| **Framaforms** | The host also | Form lives 6 months by default | Non-profit, open source | Older look; response limit not checked |
| **Own form on fenmark.app** | Only the maintainer | None | No third party | The site is static: it needs a new backend, storage and spam protection |

Not suitable: Google Forms (trust), and Buttondown surveys (answers are recorded for each subscriber).

### Test form result (2026-12-28)

A guest test form with the 7 questions was made on cryptpad.fr and tested in Microsoft Edge without a window.

- One test answer from a phone-size window (390 px) was sent without an account, and the author view showed it with charts. Export buttons exist, but were not used.
- The form shows "Responses to this form are anonymized", and lets the person edit or delete the answer from the same browser.
- The respondent page made requests only to `cryptpad.fr` and `sandbox.cryptpad.info`.
- CryptPad showed its own donation request to the form author after some visits. The first visit of the respondent did not show it.
- A guest form has only a secret author link. Without that link, access to the answers is lost, so an account must own the final form.

## Recommended direction

1. **Validate and fix F6 first** (TODO-0216), so that the survey link does not lock a journal.
2. **Use a stable address**, for example `fenmark.app/survey`. The page says what is collected, who hosts it, and the closing date, then links to the form. The tool can change, and old app versions show "closed, thank you" and not a dead link.
3. **Put no data in the link**: no version, system, language or identifier. If the version is important, ask for it in the survey.
4. **Keep it to about 2 minutes, with all questions optional.** The final form has 7 questions, a field for other comments and an optional e-mail field. Tell users not to paste diary text. An optional e-mail field is at the end of the same form (maintainer, 2026-12-28). The form says that answers with an address are not anonymous to us.
5. **Publish it as one `announcement` entry** in the next release, and at the same time in the newsletter, GitHub Discussions and the website. Close it after 6 to 8 weeks. No popup and no reminder.
6. **Publish the results** and what changes because of them. This gives a reason to answer the next one.
7. **Add option B** as a permanent channel. It continues to work after the survey closes.

### Draft questions

The intro says that CryptPad hosts the form, why it is safe, and that e-mail to `minidiarium@gmail.com` is also welcome (maintainer, 2026-12-28).

All optional.

1. How long have you used Fenmark? (a few days / less than 3 months / 3 months or more / I stopped using it)
2. How often do you write? (most days / about once a week / sometimes / I only tried it)
3. What do you like most? (open)
4. What do you dislike, or what is missing? (open)
5. Overall, how satisfied are you with Fenmark? (very satisfied / satisfied / neutral / dissatisfied / very dissatisfied)
6. Fenmark is free and open source. How would you prefer to support it, if at all? Select all that apply. (one-time donation / small monthly donation / pay for optional extras / help in other ways / I prefer not to / I did not know that I could)
7. If you selected optional extras: what would be worth paying for? (open)
8. Is there anything else that you want to tell us? (open)
9. E-mail address (optional), only for contact about this survey

Text before question 6: "Fenmark is free and open source, and there are no plans to charge for what it does today. This question only helps us understand what people think."

Question 5 replaces "How disappointed would you be if you could no longer use Fenmark?". The maintainer found it alarming: it can suggest that the project will stop.

Question 6 measures intention, and people often say yes more easily than they pay. Compare it with the real Ko-fi numbers. For question 1, "less than 3 months" also means that the installed base is new, because the project started in February 2026.

## Risks and unknowns

- **Bias.** The survey does not reach people who left or do not update. Use it to find problems and words, not to calculate percentages for all users.
- **"Anonymous" is a security claim.** The [CryptPad.fr privacy policy](https://cryptpad.fr/pad/#/2/pad/view/GcNjAWmK6YDB3EO2IipRZ0fUe89j43Ryqeb4fjkjehE/) (2023-12-19) says that CryptPad has access to the IP address, and that it stores only the first 3 numbers of it. The form intro says that CryptPad can see the address and that Fenmark does not get it. Second part: checked in the CryptPad source (client `6d98ed6`, server package 1.0.8) on 2026-12-28; the running service was not inspected.
- **The paid features question can cause alarm.** `DONATE.md` promises "no features held back behind a paywall", and `PHILOSOPHY.md` excludes payments in the app. The text before question 6 gives the current plan, not a guarantee (D5).
- **E-mail addresses are personal data.** The privacy page must say why we collect them and when we delete them, before the survey opens.
- **Spam.** The form is public. Check: read the answers weekly, and close the form if necessary.
- **CryptPad with a screen reader** is not tested. Check: a manual test before the survey opens.

## Decisions

| ID | Question | Recommended | User answer (date) |
|---|---|---|---|
| D1 | Which decision must the survey support? | Roadmap, with one positioning question | No specific decision: a general picture of likes, dislikes, donations and paid extras (2026-12-28) |
| D2 | Which form tool? | CryptPad Forms, after one test form; Tally if the test is poor | CryptPad Forms (2026-12-28) |
| D3 | Add the permanent anonymous option to the Feedback dialog? | Yes, in the same release | Yes (2026-12-28) |
| D4 | Wait for the next normal release? | Yes | Yes (2026-12-28) |
| D5 | Ask about paid extras, and promise that current features stay free? | Yes to both | Yes, but do not oversell the promise (2026-12-28) |

## Sources

All checked on 2026-12-28.

- `PHILOSOPHY.md`, Non-Negotiables: no network access; links go to the system browser
- `src/state/notifications.ts`, `public/notifications.json`, `src/lib/dialog.ts`, `src/state/preferences.ts`
- GitHub API (releases, issues, discussions) and <https://flathub.org/api/v2/stats/io.github.fjrevoredo.mini-diarium>
- <https://docs.cryptpad.org/en/user_guide/apps/form.html>: closing date, anonymize, guest access
- <https://docs.cryptpad.org/en/user_guide/user_account.html>: 3-month limit for guests
- <https://cryptpad.org/apps/form/>: end-to-end encryption (vendor statement)
- <https://tally.so/help/gdpr>: storage in Europe (vendor statement)
- <https://discuss.privacyguides.net/t/which-form-poll-survey-tool-to-use/34606>: comments on Tally scripts (forum opinion, read as a search summary)
- <https://docs.buttondown.com/surveys> and <https://buttondown.com/features/surveys>: surveys for subscribers (partly read as a search summary)
- <https://formbricks.com/pricing?type=cloud>, <https://www.limesurvey.org/pricing>, <https://framaforms.org/abc/en/>: limits, prices, hosting
- <https://www.limesurvey.org/manual/The_free_plan>: 25 responses a month (read as a search summary)
- <https://tally.so/help/pricing> and <https://www.tally.so/features>: unlimited responses, country from IP address (read as a search summary)
- `DONATE.md`: no paywall promise
