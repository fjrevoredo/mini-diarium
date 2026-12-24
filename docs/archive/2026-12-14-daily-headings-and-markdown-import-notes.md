# Notes — 2026-12-14-daily-headings-and-markdown-import-plan.md

Append-only evidence and run ledger for [2026-12-14-daily-headings-and-markdown-import-plan.md](2026-12-14-daily-headings-and-markdown-import-plan.md), written by `plan-status.py note`. The plan keeps at most 3 result lines per task.

- 2026-12-15 21:11 UTC — Task 1.1: insertContent at the cursor merged into lists and quotes and replaced a final rule; src/lib/append-html.ts uses insertContentAt (step 3 of the task)
- 2026-12-15 21:31 UTC — Task 2.1: WebView2 159, Windows 11, real key event (keybd_event): page gets keydown code=Digit1 key=1 ctrlKey=true altKey=false isTrusted=true; window does not react; heading inserted. Not tested: macOS (WKWebView), Linux (WebKitGTK).
- 2026-12-15 21:32 UTC — Task 4.3: Dev app, synthetic journal: mouse, menu keys (Enter) and Ctrl+1 insert; typing continues under the heading without a click. v15 copy (entry_templates dropped, version 15) migrates to v16, entry kept. Key replacement: ciphertext changes, headings readable after lock and unlock. 480 px, light and dark, long German heading: menu truncates.
- 2026-12-15 21:42 UTC — Task 4.2: 2026-12-15 Windows, clean mode: 7 of 7 spec files pass, daily-headings included. The first start failed before any spec: msedgedriver unpack fails when PowerShell 7 starts the run. Git Bash works.
- 2026-12-15 21:45 UTC — Task 4.5: 2026-12-15 Pre-flight: pre-commit, locales, build, clippy, cargo test (1079) and Vitest (1576) pass; patch coverage 98.5 %; second website build changed no file. The local CRAP report lists verify_key_decrypts and create_schema, but their control flow did not change: the Windows coverage data marks the lines of the SQL text as not executed.
