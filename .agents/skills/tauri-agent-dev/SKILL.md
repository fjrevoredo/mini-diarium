---
name: tauri-agent-dev
description: |
  Spawn, probe, and stop Mini Diarium's live Windows Tauri dev app with WebView2 CDP enabled, then hand control to agent-browser for real UI inspection. Use this whenever the user wants to manually test the real desktop UI, drive the dev app, verify a bug or preference in the actual window, inspect localStorage, take a real screenshot, or "actually try it in the app" instead of relying only on unit tests or WDIO. Also covers flows that open a native file/save dialog and async race tests (fake the dialog, hold a backend call, then navigate away) through IPC interception. Triggers: manually test the UI, drive the dev app, verify in the real UI, agent dev mode, spawn the dev app, open the running app and check, inspect the live Tauri window.
---

# Tauri Agent Dev

## Platform Support

- Use this skill on Windows only.
- Do not use it on macOS or Linux. WebView2 CDP is the mechanism here; the other Tauri webviews do not match this flow.

## Start A Session

Use Windows PowerShell at the intended checkout. See [the local setup guide](../../../docs/agent-development.md) for all commands, expected diagnostics and recovery. No launcher command downloads a runner. Run `bun run agent:doctor` first and review failures and local changes. Its checkout report is for local use only.

1. Run `bun run agent:dev:start` in a background tool session. Allow a cold compile. Use `-- --timeout 480` to extend the default 360 seconds.
2. Run `bun run agent:dev:status` for progress and `bun run agent:dev:probe` for readiness. Wait for running true and sandbox mode. Stop on a foreign owner, failed startup or deadline. Never attach by guessing a port or by matching a page title.
3. Use a unique agent-browser session for this checkout and the returned port. Keep the same session on subsequent calls. Verify the app page, journal path and fixture before writing. Do not copy raw WebSocket endpoints, logs, journal text or paths into evidence.

```powershell
$session = node scripts/agent-dev/lifecycle.mjs probe | ConvertFrom-Json
if (!$session.running -or $session.mode -ne 'sandbox') { throw 'No verified sandbox' }
$env:AGENT_BROWSER_SESSION = "fenmark-$($session.id)"
agent-browser connect $session.port
```

On a fresh sandbox, `bun run agent:dev:fixture -- all` seeds and verifies synthetic journals. Use `bun run agent:dev:fixture -- all verify` for an existing set. For race tests prefer [withIPC](../../../scripts/agent-dev/ipc.mjs) to arbitrary sleeps. `bun run agent:dev:fixture -- ipc` checks the driver against a harmless command. Keep fixtures out of personal profiles.

## Drive The UI

After `agent-browser connect`, use the normal browser-driving loop:

1. `agent-browser snapshot`
2. click or fill controls
3. re-snapshot after meaningful UI transitions
4. use eval for DOM or `localStorage` reads
5. take screenshots when the user needs proof

PowerShell notes:

- Quote `@eNNN` refs. Use `agent-browser click '@e5'`, not `agent-browser click @e5`.

- **Pass every non-trivial `eval` script as a single-quoted here-string, never as an inline
  double-quoted argument.** PowerShell eats backslash-escaped quotes inside a `"…"` argument, so JS
  containing quoted selectors arrives at the browser mangled. This call:

  ```powershell
  agent-browser eval "(function(){ document.querySelectorAll('a[aria-label^=\"Open entry\"]') })()"
  ```

  fails with `'a[aria-label^= Open entry]' is not a valid selector` — the inner quotes were stripped,
  not escaped. The failure looks like a bad selector, so it sends you rewriting correct JS. Use:

  ```powershell
  $js = @'
  (function(){
    const rows = Array.from(document.querySelectorAll('li button'))
      .filter(b => (b.getAttribute('aria-label') || '').startsWith('Open entry'));
    return { count: rows.length };
  })()
  '@
  $js | agent-browser eval --stdin
  ```

  The `@'…'@` form is literal — no `$`, backtick, or quote interpretation — and piping to `--stdin`
  avoids both PowerShell quote stripping and Windows `mise` batch-shim failures (`mise ERROR batch
  file arguments are invalid` on multi-line argv). The closing `'@` **must** be at column 0 on its
  own line. As a bonus, `startsWith`/`includes` filtering in JS avoids CSS attribute-selector
  quoting entirely.

**Stale ref warning**: `@eNNN` refs are assigned at snapshot time. Any DOM mutation (tab switch,
scroll, dialog open/close) can reassign refs so an old ref silently targets a different element.
For controls inside scrollable panels or dialogs, prefer CSS selectors or JS eval with label-text
matching over bare `@eNNN` refs. Always re-snapshot after a meaningful transition before clicking
a ref from a previous snapshot.

**`type` requires the selector and text in the same call**: `agent-browser type <sel> <text>` takes
both arguments together — e.g. `agent-browser type '@e15' 'some text'`. Calling `click '@e15'` and
then `type` with only the text string (no selector) is a **silent no-op**: it returns success but
nothing is typed, and there is no error to signal the mistake. If `eval`'d editor/input content comes
back empty after a `type` call, check this first before assuming a focus or timing problem.

**Don't burn a full wakeup/turn-cycle on a sub-second wait**: known short timers (e.g. the 500ms
autosave debounce) don't need `ScheduleWakeup` or a minute-long pause — that wastes a conversation
turn per check. Use a short shell-level wait (`sleep 1-2` inline before the next command, or a tight
`Monitor` poll loop) so the verification stays in the same turn.

## Stable Selectors

Prefer the app's documented `data-testid` hooks where they exist. Do not invent new ones.

**The canonical list is the `data-testid` table in [`src/CLAUDE.md`](../../../src/CLAUDE.md) — read it
there rather than trusting a copy.** It is maintained as E2E contract and grows whenever a new
testid ships; a duplicated list here goes stale silently and sends you hunting by text for controls
that already have a stable hook. The ones you reach for most in this workflow:

| Purpose | testid |
|---|---|
| Journal creation | `journal-missing-create-button` (fresh sandbox), `password-create-input`, `password-repeat-input`, `create-journal-button` |
| Journal unlock | `password-unlock-input`, `unlock-journal-button` |
| Header | `toggle-sidebar-button`, `lock-journal-button`, `search-button`, `timeline-toggle-button`, `header-date-title`, `header-prev-day-button`, `header-next-day-button` |
| Overflow menu | `header-more-menu-trigger`, then `header-more-menu-{preferences,statistics,import,export}-item` |
| Overlays (assert open) | `preferences-overlay`, `stats-overlay`, `import-overlay`, `export-overlay`, `search-overlay` |
| Onboarding | `onboarding-next-btn` |
| Editor | `title-input`, `entry-nav-bar`, `entry-{prev,next,add,delete,lock}-button`, `entry-number-button-{N}` |
| Calendar | `calendar-day-YYYY-MM-DD` |

Preferences has no `data-testid`s, but it does have stable `id` attributes — use those, not visible
text (text matching breaks under a non-English `language` preference):

- Tabs: `#pref-tab-general`, `#pref-tab-writing`, `#pref-tab-security`, `#pref-tab-data`,
  `#pref-tab-backups`, `#pref-tab-advanced`. Note `writing` and `security` render **only while unlocked**
  (`PreferencesOverlay.tsx`), so unlock before reaching for them.
- Controls: e.g. `#pref-first-day`, `#pref-timeline-date-format`, `#show-timeline-preview`,
  `#hide-titles`, `#allow-future`, `#enable-spellcheck`, `#editor-font-size`.

## Common Recipes

### Create Or Unlock A Journal

For a fresh sandbox:

1. click `journal-missing-create-button`
2. fill `password-create-input`
3. fill `password-repeat-input`
4. click `create-journal-button`

For an existing sandbox journal:

1. fill `password-unlock-input`
2. click `unlock-journal-button`

### Dismiss The Onboarding Tour (do this immediately after creating a journal)

**A fresh sandbox always lands in the onboarding tour, and its overlay swallows clicks aimed at the
header.** This is not an occasional annoyance — it fires on every first run, and the symptom is
misleading: `agent-browser click '[data-testid=header-more-menu-trigger]'` reports `✓ Done`, the menu
never opens, and the follow-up click on a menu item fails with `Element not found`. It reads like a
broken menu or a stale ref. Check for `onboarding-next-btn` in the DOM before believing that.

Don't step through the tour by hand and don't try to pre-seed its localStorage key — the key is
`onboarding-shown-{activeJournalId}` (`src/state/onboarding.ts`), and the journal id does not exist
until after creation. Click through to the end in one eval instead; the loop is id-agnostic and
survives the tour gaining or losing steps:

```powershell
$js = @'
(function(){
  let clicks = 0;
  for (let i = 0; i < 12; i++) {
    const b = document.querySelector('[data-testid=onboarding-next-btn]');
    if (!b) break;
    b.click(); clicks++;
  }
  return { clicks, stillThere: !!document.querySelector('[data-testid=onboarding-next-btn]') };
})()
'@
$js | agent-browser eval --stdin
```

Expect `stillThere: false`. The final click calls `dismissOnboarding()`, which persists the key, so
the tour stays gone for the rest of the sandbox's life — including across reloads.

### Read Or Verify Preferences

Open Preferences via `header-more-menu-trigger` → `header-more-menu-preferences-item` (dismiss the
onboarding tour first — see above, or the trigger click silently does nothing), then click the tab
by id (`#pref-tab-writing`, etc.).

To inspect saved preferences directly:

```javascript
JSON.parse(localStorage.getItem('preferences') ?? '{}');
```

Typical checks:

- `autoLockEnabled`
- `autoLockTimeout`
- `language`
- `editorFontFamily`

**Auto-lock timer interference**: If `autoLockTimeout` is short (< 30 s), the journal will lock
between CDP roundtrips — `eval` calls do not dispatch DOM activity events and therefore do not
reset the idle timer.

**A bare `localStorage.setItem('preferences', ...)` write does not fix this** — confirmed empirically,
not just by reading the source. `preferences` (`src/state/preferences.ts`) is a Solid signal created
once at module load (`createSignal(loadPreferences())`); the running app never re-reads `localStorage`
on its own, so writing to it directly changes only what a *future* page load will pick up, not the
live in-memory value the idle timer effect (`App.tsx`) actually reads. A session that patches
`localStorage` this way and keeps driving the UI will still hit the original timeout and lock
mid-session, which looks like a flaky app rather than a stale-write bug.

Two ways to actually change the live value:

1. **Drive the real Preferences → Security UI** (reliable, no reload needed): open Preferences,
   click `#pref-tab-security`, toggle the "Lock after inactivity" checkbox and/or set the timeout
   input via the native-setter + `input`/`blur`-event pattern (see "Compound Eval for Atomic UI
   Chains"). This calls the app's own `setPreferences()`, so the live signal updates immediately.
2. **Write `localStorage` then reload the page** (`agent-browser reload` or `eval location.reload()`):
   the fresh module load re-reads the patched value. Necessary when the app is on the lock screen
   and the Security tab isn't reachable yet.

```javascript
// Extend timeout so the journal stays unlocked during the session — pairs with either method above
(function() {
  const p = JSON.parse(localStorage.getItem('preferences') ?? '{}');
  p.autoLockTimeout = 600;
  localStorage.setItem('preferences', JSON.stringify(p));
})();
```

Run this eval immediately after unlocking, before taking the first snapshot, and reload afterward if
you used method 2. Restore the original value when done if needed.

### Navigate A Scrollable Preferences Dialog

The Preferences dialog clips its content with a scrollable container — not the `[role="tabpanel"]`
element itself (which has `overflow: visible`). The actual scroller has class `.flex-1.overflow-y-auto`.

**Correct approach — scroll a specific element into view:**

```javascript
// Works: scrolls a target element into the visible area
document.querySelector('#some-element-id').scrollIntoView({behavior: 'instant', block: 'center'});

// Or find by label text:
Array.from(document.querySelectorAll('input[type="checkbox"]'))
  .find(el => el.labels?.[0]?.textContent?.trim() === 'Lock after inactivity')
  ?.scrollIntoView({behavior: 'instant', block: 'center'});
```

**Wrong approach — setting `scrollTop` on the tabpanel:**

```javascript
// Does NOT work: the tabpanel has overflow:visible
document.querySelector('[role="tabpanel"]').scrollTop = 400;
```

After `scrollIntoView`, take a screenshot to confirm the element is visible before clicking.

### Compound Eval for Atomic UI Chains

When multiple UI interactions must happen without a roundtrip gap (e.g., to avoid the auto-lock
timer or avoid stale refs), chain them in a single `eval` call:

```javascript
(function() {
  // 1. Open a dialog
  const openBtn = document.querySelector('[data-testid=header-more-menu-preferences-item]');
  if (!openBtn) return {error: 'menu item not found — is the overflow menu open?'};
  openBtn.click();

  // 2. Navigate to a tab (by id — text matching breaks under a non-English language pref)
  const tab = document.querySelector('#pref-tab-security');
  if (!tab) return {error: 'tab not found — unlocked?'};
  tab.click();

  // 3. Read a UI control state
  const cb = Array.from(document.querySelectorAll('input[type="checkbox"]'))
    .find(el => el.labels?.[0]?.textContent?.trim() === 'Lock after inactivity');
  if (!cb) return {error: 'checkbox not found'};
  cb.scrollIntoView({block: 'center'});
  return {checkboxChecked: cb.checked};
})()
```

Use this pattern when:
- The idle timer is short and would fire between steps
- You need to read state immediately after opening a dialog (before refs can go stale)
- You're verifying that a setting persisted after Save + re-open in one shot

### Fake Native Dialogs And Slow Backend Calls (IPC Interception)

Use this for any flow that opens a native OS dialog (file open/save, `confirm` from
`src/lib/dialog.ts`) and for race tests ("the reply arrives after the user navigated away").

**Never click a control that opens a native dialog until the interceptor below is installed and
verified.** CDP cannot see or drive a native dialog. The click opens a real OS window, and the app's
`await` hangs until the dialog closes. One easy to miss case is the journal picker: "Create New
Journal" (`src/components/auth/JournalPicker.tsx`) opens the native save dialog at once. If a dialog
is already open, see "Close A Stray Native Dialog".

**Intercept `window.fetch`, not `__TAURI_INTERNALS__.invoke`.** `invoke` (and `ipc`) are
non-writable, non-configurable properties: an assignment to them fails silently in non-strict
eval code, so the "wrapped" check passes while the real `invoke` still runs. Every IPC call
goes through `fetch('http://ipc.localhost/<command>', { body: JSON args })`, and `fetch` is
writable. Plugin commands are URL-encoded in the path (`plugin:dialog|open` →
`plugin%3Adialog%7Copen`). A fake reply needs the `Tauri-Response: ok` header (or `error`) and
a JSON content type.

```powershell
$js = @'
(function(){
  if (!window.__origFetch) window.__origFetch = window.fetch.bind(window);
  window.__ipcLog = [];
  window.__ipcSeen = 0; // every IPC call, to prove the wrapper is on the real path
  // Edit these per test. FAKES: command -> reply. DELAYS: command -> ms before the real call.
  const FAKES = { 'plugin:dialog|open': ['C:\\path\\to\\scratchpad\\test-file.pdf'] };
  const DELAYS = { 'add_entry_attachment': 6000 };
  window.fetch = async (input, init) => {
    const url = String(input?.url ?? input);
    if (!url.startsWith('http://ipc.localhost/')) return window.__origFetch(input, init);
    const cmd = decodeURIComponent(url.slice('http://ipc.localhost/'.length));
    window.__ipcSeen++;
    if (cmd in FAKES) {
      window.__ipcLog.push(`${cmd}: faked`);
      return new Response(JSON.stringify(FAKES[cmd]),
        { headers: { 'Content-Type': 'application/json', 'Tauri-Response': 'ok' } });
    }
    if (cmd in DELAYS) {
      window.__ipcLog.push(cmd + " held");
      await new Promise(r => setTimeout(r, DELAYS[cmd]));
      const res = await window.__origFetch(input, init);
      window.__ipcLog.push(cmd + " returned");
      return res;
    }
    return window.__origFetch(input, init);
  };
  return { installed: window.fetch !== window.__origFetch };
})()
'@
$js | agent-browser eval --stdin
```

Rules:

- Verify before the first dialog click: `installed: true`, then do a harmless action that
  calls the backend (for example click a `calendar-day-*`) and check `window.__ipcSeen > 0`. A page reload (HMR, `location.reload()`)
  removes the wrapper; reinstall after any reload.
- A delayed command still runs on the **real** backend, so a race test gets the real error text.
  Put the delay before the real call to copy a slow backend step that runs before the write.
- Create test files in the scratchpad directory, never in the repo.
- Read the outcome from `window.__ipcLog` plus a state eval (testids, `[role=alert]`,
  `disabled`), taken at fixed points: before the context change, right after it, and after the
  held call settles.

**Editor facts that shape race tests:**

- A day has no entry (and no tag/attachment strip) until the first keystroke in the title or
  body. Type one character to create the entry.
- Leaving an entry whose saved content would be lost opens the in-app leave dialog
  (`confirm-dialog`, "Delete entry"). Navigation waits for it. Use
  `confirm-dialog-confirm-button` to delete the entry during a held call, or
  `confirm-dialog-cancel-button` to stay. Check for `confirm-dialog` after each navigation click.
- For the "target" side of a switch, give the other day an entry first; otherwise the strip
  unmounts and there is nothing to observe.

### Close A Stray Native Dialog

1. Run `bun run agent:dev:probe`. Confirm that the sandbox session is running.
2. Run `agent-desktop list-windows`. Identify the sandbox app window by its PID. Verify
   that the process runs this checkout's `target/debug/mini-diarium.exe` and descends from
   the verified session launcher in `.agent-dev/state.json`.
3. Match the file dialog's `pid` to the verified app PID. Record the dialog window ID.
   If the owner is unclear, ask the user to close the dialog.
4. Run `agent-desktop find --window-id "<id>" --role button --name Cancel --exact`.
   Use the Cancel label in the Windows display language. Click the returned ref with
   `agent-desktop click "<ref>"`.
5. Run `agent-desktop list-windows` again. Verify that the recorded dialog window ID
   is gone. Check the owner of each additional dialog before you act on it.

If `find` returns `PERM_DENIED` for the state folder, set `AGENT_DESKTOP_HOME`
to a new absolute folder for these commands. If the tool is unavailable or still fails, ask
the user to close the dialog.

### Capture A Screenshot

Use agent-browser's screenshot flow after the app is in the exact state the user cares about. Prefer this over describing the UI from memory.

## End The Session

Always stop the dev session before finishing the task (PowerShell tool, see note in "Start A Session"):

```bash
bun run agent:dev:stop
```

Optional:

```bash
bun run agent:dev:stop -- --keep-sandbox
```

Stop verifies the recorded process tree and both listeners. It force-stops the development tree and removes its sandbox unless explicitly retained. Test graceful exit through the native window first.

If `agent:dev:stop` fails during sandbox deletion with a transient WebView file lock (`EBUSY` on a file under `.agent-dev/sandbox/webview/EBWebView/...`), immediately retry with `--keep-sandbox`. Treat that as the normal fallback: the important part is stopping the managed processes and closing the CDP port, not forcing one last WebView cache file to be deleted in the same step.

## Sandbox Semantics

- Default mode is sandboxed.
- Sandbox paths live under `.agent-dev/sandbox/`: app config at `.agent-dev/sandbox/app/config.json`, journal databases at `.agent-dev/sandbox/data/`, and WebView2 profile at `.agent-dev/sandbox/webview/`.
- Start seeds `config.json` with a single sandbox journal on first run, so the app does not fall back to the journal picker.
- The launcher isolates the app directory and WebView profile and clears the inherited data directory override. Normal active-journal selection and custom filenames apply.
- WebView storage is isolated under the sandbox too, so preferences and other `localStorage` state start clean on a fresh sandbox.
- First launch against an empty sandbox lands on the "Journal file not found" screen, because the seeded journal has no file. Click `journal-missing-create-button` to create it.
- A retained local-only journal unlocks automatically. Verify the selected file before using it.
- Never use `--use-real-config` for automated testing. It exposes real data to the debug session.

## Release Build With Its Own Data

Use this for a speed or memory measurement, or for a try by the user.

- `bun run tauri build --no-bundle` makes `target/release/mini-diarium.exe` with the frontend inside. Start a copy in a scratch folder, so that a later build does not find the file in use.
- Set `MINI_DIARIUM_APP_DIR`, `MINI_DIARIUM_WEBVIEW_DATA_DIR` and `MINI_DIARIUM_FONTS_DIR` to folders in the scratch folder, set `MINI_DIARIUM_E2E=1`, and remove an inherited `MINI_DIARIUM_DATA_DIR`. Without `MINI_DIARIUM_APP_DIR` the app opens the user's real data.
- `MINI_DIARIUM_E2E=1` keeps the window state out of the real app folder. The window starts at 800×660.
- For CDP, also set `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-address=127.0.0.1 --remote-debugging-port=<port>'`.

## Troubleshooting

- Cold builds can take minutes. Use status to see the last phase.
- A missing state record is not proof of readiness. Inspect status and the launcher exit code.
- **Clicks report `✓ Done` but nothing happens, then the next selector is `Element not found`**: on a fresh sandbox this is the onboarding tour overlay intercepting the click, not a broken control. Check for `[data-testid=onboarding-next-btn]` and dismiss it — see "Dismiss The Onboarding Tour".
- **`probe` immediately reports `phase: "stale"` right after `agent:dev:start` exited 0**: some tool harnesses wrap each command in a Windows Job Object and terminate the child process tree when the command returns. Run `node scripts/agent-dev/lifecycle.mjs start`, your verification steps, and `node scripts/agent-dev/lifecycle.mjs stop` (in a `finally` block) within one script invocation.
- **`agent-browser` fails with `Invalid response: EOF` on WebView2 CDP or `mise ERROR batch file arguments are invalid`**: pipe multi-line JS via `$js | agent-browser eval --stdin`; if the `agent-browser` daemon still drops the WebView2 CDP connection, connect directly with Playwright's `chromium.connectOverCDP("http://127.0.0.1:" + port)` (already installed and used by `scripts/agent-dev/fixtures.mjs` and `scripts/agent-dev/ipc.mjs`).
- **`eval` fails with `'…' is not a valid selector` on JS you know is correct**: PowerShell stripped the escaped inner quotes. Re-send the script as a `@'…'@` here-string piped to `agent-browser eval --stdin` — see the PowerShell notes under "Drive The UI".
- **A wrapper around `__TAURI_INTERNALS__.invoke` "installs" but sees no calls**: `invoke` is non-writable, so the assignment failed silently. Wrap `window.fetch` instead — see "Fake Native Dialogs And Slow Backend Calls".
- **A click hangs the flow and the user reports an open OS file dialog**: a native dialog opened without a fake. Close it yourself (see "Close A Stray Native Dialog"), then install the IPC interceptor before you click again.
- Default ports are selected automatically. An explicitly occupied port fails. Use the returned port.
- If start succeeds but the page target is not immediately recorded, run `bun run agent:dev:probe` until it reports the page target. Probe resolves the current page target from the live `/json` list.
- If probe says `cdp unreachable`, inspect `.agent-dev/dev.log`.
- If probe says the managed PIDs are not alive, the dev session is gone. Start a new one.
- Stop fails with `foreign journal path` when the sandbox journal list is empty. If your test removed the last journal, add an entry with the path `.agent-dev/sandbox/data` to the sandbox `config.json`, then stop again.
- If a stop attempt fails, do not delete `.agent-dev/state.json` by hand until you understand which root is still alive.
- If `agent:dev:stop` fails with `EBUSY` while deleting a WebView cache file, rerun `bun run agent:dev:stop -- --keep-sandbox`. Verify that the reported port is closed; if it is, the session shutdown is good enough for task cleanup.
- **Journal locks repeatedly during session**: If the app is configured with a short `autoLockTimeout` (< 30 s), the idle timer fires between CDP roundtrips. `eval` calls do not count as user activity. A bare `localStorage` patch does **not** fix this on its own — it only changes what a future page load reads, not the live in-memory value the idle timer effect actually uses. Drive the real Preferences → Security UI to change it live, or patch `localStorage` and then reload — see "Auto-lock timer interference" under "Read Or Verify Preferences" above.
- **Dev server reports `ready` but the page never loads past "Loading Mini Diarium..." / `agent-browser` snapshot returns `(empty page)` forever**: Vite's dependency optimizer can wedge itself into a state where it logs `ready in NNN ms` and accepts the TCP connection (`Get-NetTCPConnection -LocalPort 1420` shows `Listen`/`Established`), but never actually completes an HTTP response for `/src/index.tsx` or any other module — `curl`/`Invoke-WebRequest` to `http://localhost:1420/` hang and time out even though the port is open. This is a stale `node_modules/.vite` optimizer cache, not a CDP/agent-browser problem or an app bug — confirm with a direct request to the dev server port before assuming the browser side is at fault. Fix: `bun run agent:dev:stop`, delete `node_modules/.vite`, then `bun run agent:dev:start` again. The next start takes longer (full dependency re-bundle) but comes up clean.

## What This Skill Does Not Do

- It does not replace WDIO or CI E2E coverage.
- It does not support production builds.
- It does not support macOS or Linux.
- It does not bundle browser automation itself; it relies on the separate `agent-browser` capability after startup.
