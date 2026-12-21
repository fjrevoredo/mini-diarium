# Running isolated Fenmark desktop checks on Windows

Use PowerShell at the intended worktree root. These tools run the local Tauri CLI, Vite and Playwright without installing packages. The desktop controls require Windows, WebView2, Rust and the project dependencies. Use a disposable checkout with synthetic data. Keep debug ports, raw logs, journal files, state and screenshots local.

## Check the checkout

```powershell
bun run agent:doctor
```

This command also works on macOS and Linux, where it skips the WebView2 and port checks. The rest of this guide needs Windows.

With only Node available, run `node scripts/agent-dev/doctor.mjs`. Its JSON includes checkout information and dirty paths. Share only relevant, redacted check statuses. A failed prerequisite exits nonzero. Warnings cover version differences from CI, mirror or hook setup, and occupied default ports. The lockfile check compares direct dependency declarations. Use frozen installs and CI for full dependency resolution. The workspace probe uses offline, locked Cargo metadata.

For a new isolated checkout use `bun install --frozen-lockfile --ignore-scripts`. This intentionally skips hook and skill installation. A normal install can change the Git hook path shared by linked worktrees. Inspect `git config --show-origin --get core.hooksPath` before opting in. Repair missing skill links with `bun run sync-skills` after reviewing any drift. Edit only canonical skills under `.agents/skills`.

## Start and inspect

```powershell
bun run agent:dev:start
bun run agent:dev:status
bun run agent:dev:probe
```

The Windows launcher gives Tauri, Vite and Cargo a dedicated hidden console. Keep that console alive for the entire session. A detached process without a console can interrupt child commands with Windows exit code `0xC000013A`. When this happens during `rustc -vV`, Tauri CLI 2.12.6 can panic before it starts Vite. Use the launcher’s stop command to verify and close the whole process tree.

Start returns when the matching WebView page is available. Run it in the background if you need to watch status during compilation. Defaults begin at 9222 for DevTools and 1420 for Vite. Temporary named pipes reserve the pair between cooperating launchers until the listeners bind. The launcher clears inherited TAURI_DEV_HOST so Vite and HMR share a loopback server. Use `bun run agent:dev:start -- --port 9237 --vite 1437 --timeout 480` to require specific free ports and allow a longer build. The default timeout is 360 seconds.

Status describes the observed phase. Probe exits nonzero unless running is true. Read the actual port from that session, even when using a default. See the [desktop skill](../.agents/skills/tauri-agent-dev/SKILL.md) for driving the UI. Page readiness precedes application initialization. Wait for the intended controls.

- **Starting, building or webview** means launch is in progress. The build indication comes from a bounded log tail. The launcher never exports the tail.
- **Waiting-for-page or disconnected** means the expected page or a listener is missing. Recheck status. Never substitute the next browser you find.
- **Failed or stale** means launch failed or the process exited. Check the sanitized reason and inspect local diagnostics if needed. Stop with `--keep-sandbox` to retain the fixture before restarting. A timeout does not authorize killing another listener.
- **Foreign or invalid state** requires manual ownership verification. Inspect executable paths, creation times, ancestry, listeners and the checkout. Never delete an unfamiliar record or terminate an unrelated PID to clear the error. Legacy records without ownership information are deliberately rejected.

The normal launch uses a worktree-local Cargo target, app config, data directory and WebView profile. It does not set the E2E data override that bypasses journal selection. Retained profiles use normal journal selection. The existing `--use-real-config` escape hatch exposes personal data to debugging. Never use it for automation. Fixtures reject real mode.

## Exercise synthetic journals

On a fresh, dedicated sandbox run the following. The commands operate on the running app and change the selected journal. Do not edit at the same time.

```powershell
bun run agent:dev:fixture -- ipc
bun run agent:dev:fixture -- all seed 1000
bun run agent:dev:fixture -- pair verify
bun run agent:dev:stop -- --keep-sandbox
bun run agent:dev:start
bun run agent:dev:fixture -- all verify 1000
```

Each preset uses a dedicated local-only database. Seeding refuses to replace an existing journal. Verify reopens via the normal commands and checks the backend path, counts and fixture invariants. Use the same row count for both runs. The driver locks the editor before switching and reloads the frontend after checking the set.

| Preset | Expected result |
| --- | --- |
| empty | No entries on the fixture date |
| pair | A and B have the same entry ID and different title markers |
| multi | Two entries on one day |
| shared | Two entries share one PNG with usage count two |
| attachment | One blank entry with one file |
| snapshot | Restore a real manual snapshot after a write and confirm the original title |
| large | 1–10,000 mixed-language entries, default 1,000. Search returns the exact Japanese term count |

The IPC smoke check exercises one held request, one held response and one synthetic failure. For custom driver tests import [withIPC](../scripts/agent-dev/ipc.mjs) in a Playwright script using a verified sandbox page.

```js
await withIPC(page, 'search_entries', 'response', async (control) => {
  const pending = page.evaluate(() =>
    window.__TAURI_INTERNALS__.invoke('search_entries', { query: 'needle' })
  );
  await control.wait();
  // Trigger the transition under test while the response is pending.
  await control.release();
  await pending;
});
```

The optional fifth argument sets the expected call count, default one. Only the first matching call is controlled. Release before awaiting completion. Cleanup restores fetch and unblocks pending work even when assertions fail. A delayed request still reaches Rust, so never use it against real data. Evidence contains command, sequence and timing only.

## Shutdown and retention

For a native exit test close through the window, confirm stale status, then use `bun run agent:dev:stop -- --keep-sandbox` before starting again. Normal `bun run agent:dev:stop` force-stops the owned tree, verifies that both ports closed and removes the owned sandbox. This discards synthetic journals. Check the exit code. If a WebView cache file is busy, retain the sandbox and investigate before further cleanup.

```powershell
bun run agent:dev:cleanup -- --days 14
bun run agent:dev:cleanup -- --days 14 --apply
```

Cleanup reports the state and worktree Cargo and Vite cache sizes. Only completed, expired session records in `.agent-dev/history` matching this root and launch identity are eligible. Without apply it lists candidates only. It never cleans target directories, shared package caches, journals, active profiles or worktrees. The next launch truncates the local debug log.

## Repeating the performance and isolation check

Start two fresh worktrees concurrently, one with TAURI_DEV_HOST set. Compare readyMs in each local state record, Cargo's Finished duration and cleanup cache sizes. Put a synthetic sentinel in the second sandbox. Stop the first and check the second still answers, retains the sentinel and reports its own database path. Repeat in reverse. Compare the cold and unchanged warm build in each tree. Keep the existing Vite watch exclusions and per-worktree outputs. Reuse package caches. Only evaluate an optional compiler cache if installed, using separate empty targets and identical toolchains. Avoid sharing writable targets between concurrent launches.

Run `bun run test:scripts` and `bun run check:test-runners` after changes. Desktop verification is separate from the portable unit tests.
