---
title: "Fenmark 0.9.0 Security Update for Password Journals"
slug: fenmark-0-9-0-security-update
description: "Fenmark 0.9.0 fixes how password-protected journals store their encryption key. Find out which copies may be exposed and how to protect your journal."
date: 2026-12-01
updated: 2026-12-01
author: Francisco J. Revoredo
tags: Fenmark, security update, encrypted journals
excerpt: "If your journal has a password, update to Fenmark 0.9.0, unlock it with the password, and replace its encryption key."
draft: false
---

During a regular security audit, we found a vulnerability in how Fenmark stored password slots. Someone who knew about the flaw and had access to an affected journal file or backup could read it without the password. We think prior exploitation was very unlikely. Finding the flaw took a close review of how Fenmark protects the journal key, and someone would also have needed access to an affected file.

## What to do now

If your journal has a password, even if you also use a key file:

1. Update to **Fenmark 0.9.0** on every computer you use to open the journal.
2. Unlock each password-protected journal with its password.
3. Go to **Preferences → Security → Replace Encryption Key**.
4. Delete old copies and backups you no longer need, including any in cloud folders or on other devices.

If you have no reason to think someone accessed those files, these steps are preventive. Key-file-only and local-only journals are unaffected. [Technical security advisory][advisory]

## How we found it and what we know

Fenmark still rejected incorrect passwords and stored entries in encrypted form. The flaw was easy to miss in everyday use. We found it when we examined how the app protects the journal key during a regular audit of the repository.

We found no public reports of exploitation. Fenmark collects no telemetry, so we cannot tell whether someone used the flaw to read a copy offline. If you synced the files through a cloud account, put them on a shared drive, or lost a device containing them, consider who could have accessed those files.

## What the fix protects

The flaw affects password-protected journals in versions 0.1.0 through 0.8.1. In 0.9.0, unlocking with your password upgrades how Fenmark protects the key. Replacing the key then re-encrypts the journal. Your password and key files stay the same. A password change alone leaves the journal's encryption key in place.

Old copies still use the old key. Deleting unneeded copies reduces the chance that someone could get one later. If someone already obtained an affected copy, treat its contents as potentially exposed. [Encryption key replacement](/docs/preferences/#replace-the-encryption-key) · [Managing backups](/docs/backups/)

[How journal encryption works](/encrypted-journal/) · [How journal passwords protect your files](/blog/password-protected-journal-app/)

## Closing thoughts

You trust Fenmark to keep your journal private. We made a mistake that weakened that protection, and we're sorry. We found this vulnerability during a routine security audit. That's why we'll keep reviewing the code and do it more often.

[advisory]: https://github.com/fjrevoredo/mini-diarium/security/advisories/GHSA-qww8-2h7q-p3f3
