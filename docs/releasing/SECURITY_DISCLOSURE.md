# Security Vulnerability Disclosure

How the maintainer handles a security vulnerability, from report (or own finding) to the
published advisory. The public reporting policy is in [`SECURITY.md`](../../SECURITY.md).
Agents: `/runbooks security-disclosure`.

## Transparency and Trust

The goal is to be open about every security issue without making it sound worse, or better,
than it is. Users trust a project that tells them the facts early and gives them a fix.

- **Never fix silently.** Every private-track fix gets a published advisory and a CHANGELOG
  entry. A hidden fix that someone finds later costs more trust than the bug.
- **Lead with what users must do**, then who is affected, then what happened.
- **State the conditions.** Say what an attacker needs (for example "a copy of your journal
  file") and who is not affected. Concrete limits calm people more than reassurance does.
- **Calm and factual words.** No alarm words ("critical flaw", "all your data is exposed") and no
  minimizing words ("theoretical", "minor") unless they are true. Explain the CVSS score in one
  plain sentence.
- **Own it.** Say "we made a mistake in …" and what changed so it does not happen again. Do not
  blame libraries or users.
- **Be honest about limits.** If the fix cannot protect data written before it (old copies,
  backups), say so and give the remediation step.
- **Ship the fix with the news.** Publish only when the fixed release is available, and use the
  in-app release notification (see the `pre-release` runbook) to point users to the update and
  the advisory.
- **One source of truth.** The advisory has the full text; the release notes, CHANGELOG and any
  blog post stay short and link to it.

Example impact line:

> Bad: "Critical vulnerability exposes Fenmark users' data."
>
> Good: "A Markdown file imported from an untrusted source could run script in the app window.
> Journals that never imported Markdown are not affected. Update to X.Y.Z."

## Private or Public?

- **Private:** anything that can expose journal content, keys or credentials, and any defect in
  crypto, auth slots or key handling. Follow the steps below.
- **Public:** everything else. Fix it in the open like a normal bug, and add a `### Security`
  CHANGELOG entry.

## Steps (private track)

1. **Keep it private.** No public issue, PR, discussion, TODO, CHANGELOG entry or revealing
   commit message. Keep notes outside the repo. If someone reports it publicly, ask them to use
   the private form and hide the details.
2. **Confirm it.** Check the code, find the affected versions, and get a second opinion for
   crypto or auth issues. Answer an outside reporter within about a week.
3. **Draft the advisory.** <https://github.com/fjrevoredo/mini-diarium/security/advisories/new>:
   ecosystem `Other`, package `mini-diarium`, affected and patched versions, CVSS v3.1 score,
   closest CWE, credit the reporter. Click **Request CVE** (GitHub reviews it in about 72 hours;
   the ID stays private until you publish).
4. **Fix it locally and do not push.** The repo is public, so a pushed fix discloses the bug.
   GitHub runs no CI in the advisory's private fork, so run the full local checks, E2E
   included. Use neutral words in code and commits. Add a regression test. If the defect
   affects data already on disk, give users a way to fix that data too.
5. **Release and publish on the same day.** Commit the CHANGELOG `### Security` entry and the
   `SECURITY.md` update with the release, then follow [`RELEASING.md`](RELEASING.md). When the
   GitHub Release has its installers, publish the advisory and link it from the release notes.
   Flathub and the Microsoft Store can lag; say so in the advisory.
6. **Follow up.** Thank the reporter, update `SECURITY.md` and the `security-stance` skill if
   they were wrong, and note what check would have caught the issue.

## Advisory Template

```markdown
### What you must do
1. Update to <version> or later.
2. <Any step for data written before the fix.>

### Who is affected
Affected: <who>. Not affected: <who>. What an attacker needs: <access>.
<One plain sentence that explains the CVSS score.>

### What happened
We made a mistake in <area>. <What an attacker could do.> Fixed in <version>.
<What changed so it does not happen again. What the fix cannot protect.>

### Credits
<Reporter, or omit.>
```

## Compared to Larger Projects

Larger projects add steps that Fenmark does not need. [curl](https://curl.se/dev/secprocess.html)
and [Rust](https://www.rust-lang.org/policies/security) warn Linux distributions up to 7 days or
72 hours before release; Fenmark runs all its own channels, so there is nobody to warn. They
promise a reply in 24–48 hours and use security teams and private repositories; Fenmark has
one maintainer, so it uses a GitHub draft advisory and a local fix. The core steps are the same
as in the [OpenSSF maintainer guide](https://oss-vulnerability-guide.openssf.org/maintainer-guide.html):
keep it private, fix it, release and publish together, and say plainly what users must do.
