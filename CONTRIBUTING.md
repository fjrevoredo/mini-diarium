# Contributing to Fenmark

Thanks for your interest in contributing! This guide covers everything you need to get started.

## Prerequisites

Every platform needs:

- **Git**
- **Rust**, installed with `rustup`. `rust-toolchain.toml` selects the version, `clippy`, and `rustfmt`.
- **Bun** 1.x (CI uses 1.2)
- **Node.js** 24, as in CI. Bun does not replace it: `bun run test:scripts` and `bun run pre-commit` need the real `node`.
- The system packages for your OS, listed below. See also [Tauri's prerequisites guide](https://v2.tauri.app/start/prerequisites/).

Building, testing, and `bun run pre-commit` work on all three platforms. [E2E tests](e2e/AGENTS.md) run on Windows and Linux, and the [desktop automation launcher](docs/agent-development.md) (`agent:dev:*`) runs on Windows only. `bun run agent:doctor` checks your tool versions on any of them.

### Linux

- **Ubuntu/Debian**: `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`
- **Fedora**: `webkit2gtk4.1-devel`, `javascriptcoregtk4.1-devel`, `gtk3-devel`, `libsoup3-devel`, `atk-devel`, `cairo-devel`, `gdk-pixbuf2-devel`, `glib2-devel`, `pango-devel`, `libappindicator-gtk3-devel`, `librsvg2-devel`, `patchelf`, `fuse`, `fuse-libs`
  - If `webkit2gtk4.1-devel` is not found, try `webkit2gtk6.1-devel` and `javascriptcoregtk6.1-devel` instead (newer Fedora releases)
  - If `libsoup3-devel` is not found, try `libsoup-devel`

### macOS

Install the Xcode Command Line Tools. The full Xcode app is not needed.

```bash
xcode-select --install
```

One way to install the rest is [Homebrew](https://brew.sh) with [mise](https://mise.jdx.dev):

```bash
brew install rustup mise
mise use -g node@24 bun@1.2
```

Neither one puts these tools on `PATH` by itself. Add this line to `~/.zprofile` and open a new terminal:

```bash
export PATH="$(brew --prefix rustup)/bin:$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"
```

The installers from [rustup.rs](https://rustup.rs) and [bun.sh](https://bun.sh) also work.

### Windows

- Microsoft Visual Studio C++ Build Tools
- WebView2 runtime (usually already present on Windows 10/11)
- [Git for Windows](https://git-scm.com/download/win) (`winget install --id Git.Git -e`)

Install `rustup`, Bun, and Node.js via `winget` or your preferred installer. If you work from WSL, read [Windows shells](AGENTS.md#windows-shells) first.

## Getting Started

```bash
git clone https://github.com/fjrevoredo/mini-diarium.git
cd mini-diarium
bun install
bun run tauri dev
```

`bun run tauri build` makes a release build and the installers for your OS. On macOS, making the DMG opens a Finder window; `bun run tauri build --bundles app` skips it.

## Optional Tools

### Local coverage and CRAP gates

`bun run pre-commit` works without these tools. It then prints a warning and skips backend coverage and the CRAP gate, which CI still runs. To run them locally:

```bash
rustup component add llvm-tools
cargo install cargo-llvm-cov cargo-nextest --locked
cargo install cargo-crap --version 0.6.1 --locked
```

`cargo install` puts them in `~/.cargo/bin`, which must be on `PATH`. The CRAP gate accepts only version 0.6.1.

With backend coverage on, the local patch-coverage check also counts lines that only your OS compiles, such as `#[cfg(windows)]` or `#[cfg(target_os = "macos")]` code. Codecov uses Linux coverage and does not see those lines, so a local failure that lists only such lines does not block the PR.

### Regenerating diagrams

Most contributors never need this — `bun run diagrams:check` (part of the check suite) only verifies the SVGs under `docs/diagrams/` are still current with their sources. To actually regenerate them with `bun run diagrams`, you additionally need:

- The [D2 CLI](https://d2lang.com/tour/install) v0.7.1. On Windows: `winget install --id Terrastruct.D2 -e`. With mise, on any OS: `mise use -g aqua:terrastruct/d2@0.7.1`
- A one-time Puppeteer browser fetch for the Mermaid renderer: `bunx puppeteer browsers install chrome-headless-shell` (skipped by `bun install` on purpose — see `puppeteer.skipDownload` in `package.json` — since most contributors don't need the download)

Text widths depend on the fonts of the machine, so a run on another machine can change SVGs whose sources did not change. Commit only the SVGs whose source you edited.

### E2E tests (Windows and Linux)

Install `tauri-driver` once with `cargo install tauri-driver`. See the [E2E guide](e2e/AGENTS.md) for the WebDriver backend of each OS and for the commands.

## Troubleshooting

### All platforms

- **Port 1420 is already in use**: an earlier dev session is still running. Find the process and stop it: `lsof -nP -iTCP:1420 -sTCP:LISTEN` on macOS and Linux, `Get-NetTCPConnection -LocalPort 1420 -State Listen` in PowerShell.
- **A commit from a GUI Git client fails with `bunx not found`**: the client did not inherit your shell's `PATH`. The hook also looks in the usual Bun, Cargo, mise, and Homebrew folders. If Bun is somewhere else, start the client from a terminal.

### Linux: Wayland

On Wayland-based Linux desktops (default on Fedora, newer Ubuntu), WebKit2GTK may crash with errors like:

```
Gdk-Message: Error 71 (Protocol error) dispatching to Wayland display.
Failed to create GBM buffer of size 800x753: Invalid argument
```

Fix: run `tauri dev` with X11 backend and software compositing:

```bash
GDK_BACKEND=x11 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 bun run tauri dev
```

To persist this, export the variables in your shell profile (e.g. `~/.bashrc` or `~/.zshrc`):

```bash
export GDK_BACKEND=x11
export WEBKIT_DISABLE_COMPOSITING_MODE=1
export LIBGL_ALWAYS_SOFTWARE=1
```

### macOS

- **`cargo: command not found` after `brew install rustup`**: Homebrew does not link `rustup` into `PATH`. Add its folder as shown in the [macOS prerequisites](#macos).

### Windows

- **A newly installed tool isn't found (`git`, `d2`, etc.)**: open a **new terminal window**. PATH changes made by an installer are broadcast to new processes only — a shell (or agent session) that was already running won't pick them up.
- **`bun tauri dev` is slow to become interactive, or the window opens but stays on "Loading Fenmark…"**: this was a real bug, fixed on 2026-08-21 — Vite's dev-server file watcher was walking the Cargo `target/` tree at the repo root (40 GB / ~57k files), which starved everything else the dev server had to do and could crash it outright with `EBUSY` during a `cargo build`. **Make sure `server.watch.ignored` in `vite.config.ts` contains `'**/target/**'`.** Full analysis: [`docs/archive/2026-08-21-tauri-dev-startup-slowness-rca.md`](docs/archive/2026-08-21-tauri-dev-startup-slowness-rca.md).

  If startup is still slow with that in place, it is *not* Vite's dependency optimizer — measured cold and isolated, a full re-optimize costs about 13 seconds. Excluding the repo from Windows Defender real-time scanning (elevated: `Add-MpPreference -ExclusionPath "<repo path>"`) is a reasonable thing to try, but it was investigated and never shown to be the dominant cost here; treat it as diagnostic, not a setup step.

## Development Workflow

Fenmark follows **trunk-based development**: all changes target `master` and feature branches should be short-lived (one to two days). Long-lived branches are a smell.

1. Fork the repository and create a short-lived feature branch from `master`
2. Make your changes
3. Run the full check suite (see below)
4. Open a pull request against `master`

### Incomplete features

If your feature is not ready to ship but you want to land it on `master`, gate it behind a compile-time flag before opening the PR:

- **Backend (Rust):** Add `#[cfg(feature = "experimental")]` to the command function and its `generate_handler![]` entry. Gate consumer-only imports (`use tauri::State`, `use crate::commands::auth::DiaryState`) the same way so they don't produce unused-import warnings in the default build.
- **Frontend (Vite/SolidJS):** Wrap the component render site in `<Show when={import.meta.env.VITE_EXPERIMENTAL}>`.

The `experimental` Cargo feature (`--features experimental`) and `VITE_EXPERIMENTAL=true` Vite define are the standard gates. Production builds never set either. See `docs/decisions/2026-06-feature-flags.md` for the full strategy. (Search was the first feature to graduate from this gate to production — its history is visible in `git log` for `src-tauri/src/commands/search.rs`.)

## Check Suite

Every task — feature, fix, or refactor — must pass the [post-task completion checklist](docs/best-practices/POST_TASK_BEST_PRACTICES.md) before being reported as done. That checklist covers tests, formatting, CHANGELOG entries, TODO closure, and the summary format to present.

For quick feedback during development (before running the full checklist):

```bash
bun run check        # Fast: type-check + ESLint + Prettier (~5-10 seconds)
bun run pre-commit   # Full: the above + frontend tests + backend tests + clippy (~1-2 minutes; the first run also compiles the backend)
```

Quick fixes for the most common failures:

```bash
bun run lint:fix     # Auto-fix ESLint errors
bun run format       # Auto-fix Prettier formatting
```

## Project Structure

The app has two layers:

- **Frontend** (`src/`): SolidJS with TipTap editor, UnoCSS styling, and reactive state management via signals
- **Backend** (`src-tauri/src/`): Rust with SQLite (encrypted entries), AES-256-GCM crypto, Argon2id password hashing

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the diagrams, and [AGENTS.md](AGENTS.md) for the guide of each area.

## Conventions

- **SolidJS**: Never destructure props. Use `<Show>` and `<For>` for control flow. Wrap test renders in arrow functions: `render(() => <Component />)`.
- **Rust commands**: Return `Result<T, String>`. Register new commands in both `commands/mod.rs` and `lib.rs`.
- **Dates**: Always `YYYY-MM-DD` strings. Append `T00:00:00` when constructing `Date` objects to avoid timezone shifts.
- **Naming**: Rust uses `snake_case`, TypeScript uses `camelCase`, components use `PascalCase`.

## Security

This is a privacy-focused app. When contributing, please:

- Never log, print, or serialize passwords or encryption keys
- Never store plaintext diary content in any unencrypted form on disk
- Never add network requests of any kind (no analytics, telemetry, or update checks)
- Entry operations write only to the encrypted `entries` table; there is no FTS index (it was removed in schema v4 because it stored plaintext)

See [SECURITY.md](SECURITY.md) for vulnerability reporting.
