# Exploration: Migrate the Fenmark UI to Rune

- Status: v1, draft (2026-12-22)
- Question: Is it viable, and is it desirable, to replace the SolidJS + Tauri UI with [Rune](https://github.com/anomalyco/rune), a native Rust UI framework?
- Started from: "we need to explore if it is viable (and desirable) to migrate our current UI to rune"

## Resume here

- Where we stopped: documents and source of Rune read at `dev` commit `56e9f055` (2026-12-22). No Rune code was built or run.
- Open decisions: D1.
- Next step: the maintainer answers D1.

## Summary

**Viable in part, not desirable now.** Rune can replace almost all of the app shell. It cannot replace the entry editor. The Rune editor has no model for highlight, font family, font size, text alignment, timestamps or aligned images. Fenmark stores all of these in user entries, so a load and save through the Rune editor would delete them.

The Rune maintainers declined to build a TipTap-class editor. Fenmark would have to write and own one. A hybrid (Rune shell, web editor) does not work on Linux with WebKitGTK and keeps the web engine that the migration would remove.

## Scope and assumptions

- In scope: the desktop UI, the Tauri shell, the editor, tests, packaging, fit with `PHILOSOPHY.md`.
- Out of scope: the website, the MiniDiarium+ web tier, implementation.
- Assumptions:
  - The motive is general interest, not one specific defect. Only the maintainer knows. A specific motive (for example memory use or WebKitGTK defects on Linux) can have a cheaper fix.
  - All current platforms and all stored entry formatting must continue to work. This follows from the "Easy In, Easy Out" principle, but the maintainer can change it.

## Findings

### F1. The editor is the blocker

Fenmark loads and saves each entry as HTML. The Rune `TextEdit` parses HTML into a flat model: one block type per line, plus inline marks. What the model does not know is dropped.

| Stored in Fenmark entries | Rune `TextEdit` | Result of load and save |
|---|---|---|
| Bold, italic, underline, strike, inline code, links | Marks exist | Kept |
| Headings 1-3, rules, code blocks | Blocks exist | Kept |
| Text colour | `Mark::Color` | Kept |
| Lists | Levels 0 to 3 | Kept to 4 levels; deeper levels are flattened |
| Paragraph direction (`dir`) | Written on export | Partly kept. The rule for a manual override was not checked; it needs a run |
| Images | Opt-in `<img>` mapping to an inline object with `src` and `alt` | Image kept; `figure`, alignment and `title` lost |
| Attachment references (`data-attachment-ref`) | Only `data-pill` spans are read | Lost, unless Fenmark translates them before and after |
| **Highlight** (`mark`, many colours) | No mark | **Lost** |
| **Font family and font size** | No mark | **Lost** |
| **Text alignment** | No paragraph attribute | **Lost** |
| **Timestamp mark** | No mark | **Lost** |
| Nested quotes, lists or headings in a quote | One block type per line | **Structure lost** (Rune issue 11725, confirmed by its maintainers) |

Evidence: Fenmark extension list in `src/components/editor/DiaryEditor.tsx`. Rune `crates/rune-edit/src/model.rs` (`Mark`), `crates/rune-text-types/src/block.rs` (`Block`), `crates/rune-edit/src/html/parse.rs` and `html/parse/marks.rs`, `html.rs` (`parse_style_marks`).

This gap will probably stay. Rune issue 7435 asked for a block document engine to replace ProseMirror and TipTap. The maintainers closed it: such an engine "sits outside what we want to own and maintain". They recommend an external crate. The author of that issue did build one on Rune, so it is possible, but it was a project of its own.

### F2. The hybrid does not work

- Rune can host a native view, and the app supplies the web view.
- On Linux with Wayland, WebKitGTK cannot be embedded, because it uses its own display connection (Rune issue 11503, open).
- Rune closed the request for a built-in web view as not planned (issue 9308).
- A hybrid also keeps the web engine, so it loses most of the benefit.

### F3. The rest of the shell is well covered

| Fenmark need | Rune |
|---|---|
| File dialogs, open URL, native menu, window state | Available. Native menus are not available on Linux |
| Lock on session lock or suspend | `App::on_power` reports lock, unlock and suspend |
| Calendar, dialogs, combo boxes | Available in `rune-headless` and `rune-kit` |
| Screen readers, IME, spelling, right-to-left text | Available. Some Linux IME checks are open (issue 11509) |
| Print and PDF | `rune::print` with PDF output. It needs a new entry renderer |
| Password fields | `SecretInput` and zeroized edit history |
| Packages | MSIX, zip, dmg, deb, AppImage. Fenmark also ships an `.exe` installer, MSI, Flatpak and Nix; those need custom work |

### F4. The cost is a rewrite of the UI layer

| Part | Size | Effect |
|---|---|---|
| Frontend source (TypeScript and CSS) | about 24,000 lines | Rewritten in Rust |
| Frontend tests | 143 files, about 26,500 lines | Rewritten or dropped |
| E2E tests (WebDriver) | about 2,000 lines | Rewritten for the Rune headless driver |
| Tauri command layer | 113 commands | Mostly removed or changed into direct calls |
| `mini-diarium-core` and `mini-diarium-crypto` | about 38,500 lines | **No change.** They have no Tauri dependency |

The three-crate workspace makes this migration, or any other UI change, possible without risk to the encryption and storage code. Translations could be converted, but not reused as they are.

### F5. Rune is active but very young

- The repository started on 2026-10-22, two months ago. It has about 9,900 commits, 14,000 stars, 253 open issues and an MIT licence.
- It calls itself pre-release. There are no releases or tags, and `rune-ui` is not on crates.io. An app pins a commit.
- At least 12 of the 320 unreleased changelog entries are marked as breaking.
- Issue 6275 (open) reports 94 tests that fail in both of two full runs on Linux.
- It does not take pull requests. A fix that Fenmark needs depends on its team, or on a fork.
- Two people wrote almost all of the commits. The same organisation makes OpenCode, which uses Rune. That is a strong reason for it to continue.
- The default macOS minimum of its packager is 13.0. Fenmark supports 10.15.
- It pins Rust 1.99.1. Fenmark pins 1.95.

### F6. Fit with the philosophy

| Principle | For Rune | Against Rune |
|---|---|---|
| Boring Security | No HTML or JavaScript engine shows entries, so script injection and the per-platform web request blocks go away | Its own text, image and window code is two months old and would parse private content. System web engines get security updates from the platform |
| Simple is Good | One language, one process, no IPC layer | Fenmark would own a rich-text editor |
| Easy In, Easy Out | None | F1: formatting loss in existing entries |
| Focused Scope | None | A long rewrite gives users few new functions |

Possible user benefits are lower memory use and the same rendering on all platforms. Rune reports 22 to 70 MB for a minimal window on Windows. This was not compared with Fenmark, because that needs a build and a measurement of both. The Windows installer is already 7.1 MB, so the size benefit that Electron apps get does not apply.

No open Fenmark user issue asks for something that only a native UI can give (12 open issues checked).

## Options compared

| Option | How it works | Pros | Cons | Fit |
|---|---|---|---|---|
| A. Stay on SolidJS + Tauri | No change; review Rune later | No cost, no data risk | Web view differences between platforms stay | **Best now** |
| B. Full migration | Rust UI plus a custom editor | Native UI, no web engine | F1, F4 and F5 together | Poor |
| C. Hybrid | Rune shell, web editor | Keeps TipTap | Fails on Linux; two UI stacks | Not viable |
| D. Time-boxed prototype | Throwaway app in `D:\Repos\scratch`: unlock, calendar, read-only entry | Gives real memory, IME and accessibility data | Does not remove the editor blocker | Only if the maintainer wants to learn Rune |

## Recommended direction

Option A. Keep the current UI, and look at Rune again when **all** of these are true:

1. An editor for Rune, in its core or an external crate, keeps every row of the F1 table without loss.
2. Rune publishes versioned releases with a compatibility policy.
3. The macOS minimum is acceptable to Fenmark, or Fenmark raises its own minimum for another reason.

Keep business logic in `mini-diarium-core` in the meantime. This keeps each future UI option open at no extra cost.

## Risks and unknowns

- F1 comes from the source, not from a run. A small test with real entry HTML through `TextEdit` would confirm it. It was not done because it needs a build of third-party code.
- Rune changes fast. Check F1 and F5 again before any later decision.

## Decisions

| ID | Question | Recommended | User answer (date) |
|---|---|---|---|
| D1 | Which option? | A, with the three review conditions | |

## Sources

All checked 2026-12-22.

- Rune at commit `56e9f055`: `README.md`, `ELECTRON.md`, `REACT.md`, `ARCHITECTURE.md`, `SECURITY.md`, `rust-toolchain.toml`, `crates/rune/README.md`, `crates/rune-edit/src/`, `crates/rune-cli/src/bundle/cli.rs`, `docs/kit-api-index.md`
- Rune issues: [7435](https://github.com/anomalyco/rune/issues/7435) (editor engine declined), [11725](https://github.com/anomalyco/rune/issues/11725) (HTML loss), [6841](https://github.com/anomalyco/rune/issues/6841) (images), [9308](https://github.com/anomalyco/rune/issues/9308) and [11503](https://github.com/anomalyco/rune/issues/11503) (web views), [11509](https://github.com/anomalyco/rune/issues/11509) (Linux IME), [6275](https://github.com/anomalyco/rune/issues/6275) (failing tests)
- GitHub and crates.io APIs: repository age, commits, contributors, releases, package status
- Fenmark: `src/components/editor/`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `PHILOSOPHY.md`, `docs/KNOWN_ISSUES.md`, release v0.10.1 assets, open issues
