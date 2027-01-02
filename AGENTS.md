# Fenmark (formerly Mini Diarium)

Encrypted, local-first desktop journaling app: SolidJS + Rust/Tauri v2 + SQLite, on Windows, macOS and Linux. The crates, binary and install identifiers keep the `mini-diarium` name. Principles: [PHILOSOPHY.md](PHILOSOPHY.md). System overview and diagrams: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Guides

Read the guide of an area before you change that area:

- [src/](src/AGENTS.md): SolidJS, state, i18n, TipTap, themes, `data-testid` table
- [src-tauri/ and crates/](src-tauri/AGENTS.md): crate layout, Tauri commands, schema, auth, backups, plugins, search
- [e2e/](e2e/AGENTS.md): WebdriverIO, platform differences, rules for specs
- [benchmarks/](benchmarks/AGENTS.md): metrics, release snapshots
- [website/](website/AGENTS.md): generated pages, blog, user docs, SEO
- [docs/best-practices/](docs/best-practices/README.md): durable rules for frontend, Rust, Tauri, CI and context files
- [docs/decisions/](docs/decisions/README.md): decision records. Read the matching record before you change auth, settings storage, schema, feature flags, backups, imports or exports, or plugin distribution
- [docs/todo/TODO.md](docs/todo/TODO.md): backlog. `Case: MD-CASE-*` names a case in a private archive: read it before you work on the item, if you have access. Never copy its content into this public repository

## Security Rules

- **Never** log, print, or serialize passwords or encryption keys.
- **Never** store plaintext diary content on disk in any form, search indexes and temporary files included.
- **Never** send data over the network: no analytics, no telemetry, no update checks.
- Load the `security-stance` skill before you change crypto, auth, IPC, lock behavior, storage, import/export or plugins.
- Auto-lock fires from three independent paths: idle timer, OS session events, and focus loss. A change to lock or unlock must keep all three correct (`security-stance`, Section 6).

## Execution Environment

Run commands as written from the repo root, on macOS, Linux, and Windows (PowerShell or Git Bash).

### Commands

- **Routine checks:** `bun run type-check`, `bun run lint`, `bun run test:run`, `bun run build`, `bun run validate:locales`, `bun run diagrams:check`, `cargo test --workspace`. What each composite script runs: [scripts/README.md](scripts/README.md).
- **Backend tests need `--workspace`.** `--manifest-path src-tauri/Cargo.toml` tests only the app crate and silently skips the core and crypto crates.
- **Tauri CLI:** `bun run tauri ...`. `cargo tauri` is possibly not installed.
- **Commands with side effects:** `bun run website:build-static` rewrites generated files under `website/`. `bun run diagrams` rewrites all SVGs, and text widths depend on local fonts, so commit only the SVGs whose source you edited.
- **Platform limits:** `test:e2e*` does not run on macOS. `agent:dev:*` and the `tauri-agent-dev` skill run only on Windows. Code behind `#[cfg(windows)]` or `#[cfg(target_os = "macos")]` compiles only on that OS, so run clippy and the tests there after you change it.

### Windows shells

- **WSL over a Windows checkout:** use the Windows toolchain. Put `cmd.exe /c` before every project command, `cargo` included.
- **Git Bash/MSYS:** do not use `cmd.exe /c`. MSYS rewrites `/c` into a path, so the command never runs and `cmd.exe` exits 0: a false pass. If you must use `cmd.exe`, write `MSYS_NO_PATHCONV=1 cmd.exe /c "..."`.

## Workflow

1. **Finish every task with the [post-task checklist](docs/best-practices/POST_TASK_BEST_PRACTICES.md)** and its summary template: tests, formatting, CHANGELOG entry, originating TODO.
2. **Keep user docs current.** `website/docs-src/` is the authoritative reference for how each feature works. Update it in the same task as any user-facing change.
3. **Use the repo skills:** `manual-planning` for any plan or roadmap, `todo-manager` for TODO items (never assign a TODO ID by hand), `sync-lockfiles` after a `package.json` change, `ci-gate-diagnosis` for SonarCloud, Codecov patch coverage and the Rust CRAP gate, and `runbooks` for rare maintenance work such as app icons, locales, dependency PRs and releases.
4. **Check third-party behavior in its installed source** before you implement a plan step that configures an extension, a framework or the WebView. If the source contradicts the plan, stop and report it.
5. **One logical change for each commit.** Put opportunistic refactors in a separate commit.
6. **Never change `PHILOSOPHY.md`** unless the user explicitly asks. If a change needs a new principle, propose the text and wait.
7. **Release only on request.** For the one version that the maintainer explicitly asks to release, an agent may commit, push to `master`, and push the release tag through the [release runbook](.agents/skills/runbooks/skills/release/ENTRY.md), without agent attribution. Respect its approval stops.

## Conventions

- Tauri commands return `Result<T, String>`. The frontend shows errors only through `mapTauriError()`. The backend validates all IPC input itself.
- Every lint or type suppression (`#[allow]`, `eslint-disable`, `@ts-expect-error`) has a comment that gives the reason.
- Comments say what the code does and why, in the present tense. The history of a bug or a change goes in the commit message or `CHANGELOG.md`.
- [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md) is the canonical list of limitations (`KI-*`), architectural tradeoffs (`AT-*`) and technical debt (`TD-*`). When you fix or find one, update it in the same task. Remove a fixed entry and do not use its ID again.
- Edit skills only in `.agents/skills/`. `.claude/skills/` and `.pi/skills/` are generated mirrors ([details](scripts/README.md#skill-mirrors)).
- Agent instructions live only in `AGENTS.md` files. Do not add a `CLAUDE.md`: Claude Code then stops reading the `AGENTS.md` files. Put new guidance in the most specific guide, and follow the [context file rules](docs/best-practices/CONTEXT_FILES_BEST_PRACTICES.md).
