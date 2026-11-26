---
name: security-disclosure
description: "Handle a security vulnerability in Fenmark from report or own finding to the published GitHub advisory. Use when a vulnerability is reported or found."
compatibility: Designed for Claude Code and Codex. Requires git and gh.
---

# Security Disclosure Runbook

Follow [`docs/releasing/SECURITY_DISCLOSURE.md`](../../../../../docs/releasing/SECURITY_DISCLOSURE.md).

Agent rules:

1. On the private track, never write details of the issue into a public place or a tracked repo file before release day, and never push.
2. The maintainer does every outward step: the advisory, the CVE request, contact with a reporter, push and tag. Prepare the texts; do not act unless asked.
3. Second-opinion reviews stay read-only and offline. Ask for a defensive review from the code, not an exploit proof (some provider filters block that).
