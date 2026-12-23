# Exploration: Public plugin catalog and in-app plugin management

- Status: v3, decided and reviewed (2026-12-22)
- Question: Can Fenmark have (1) a plugin repository that the website shows as a public catalog and (2) an in-app screen to install and manage plugins, without a conflict with the philosophy?
- Origin: the maintainer's request, while TODO-0183 (toolittle Tagebuch import) showed how clumsy the manual installation is.

## Resume here

- Where we stopped: D1-D5 decided, one external review done (Gemini 4 Neon), findings folded in, TODO-0184 to TODO-0190 created. TODO-0184 and TODO-0185 are implemented (2026-12-22); F3 and F8 describe the state before them.
- Open decisions: none.
- TODO-0186 is done (2026-12-22): see the [decision record](../decisions/2026-12-plugin-catalog.md).
- TODO-0187 is done (2026-12-23). F9 and the App design section describe the state before it.
- TODO-0188 is done (2026-12-23).
- TODO-0189 is done (2026-12-23): [fenmark-plugins](https://github.com/fjrevoredo/fenmark-plugins). The toolittle importer is not in it: see TODO-0191.
- TODO-0190 is done (2026-12-23): `/plugins/` on the website and the "Find more plugins" button. The website goes live with 0.11.0.
- Next step: none for the catalog. TODO-0191 waits for the person who asked for the toolittle importer.

## Summary

Viable, with one condition: **the app must never connect to the catalog.** The website is the catalog, the user's browser downloads the file, and the app installs a local file. No non-negotiable is violated.

Two things must happen first:

1. **A policy change.** `PHILOSOPHY.md` rules out "plugin marketplaces or distribution platforms" by name. This is a scope rule, not a non-negotiable, but the maintainer must change it deliberately.
2. **Safety fixes.** The documented "no file system access, no network access" is not fully true today (F3), and HTML from an import is not cleaned (F8).

The in-app screen has value without the catalog. The catalog has little value without the in-app screen. So the order is: safety fixes, policy, in-app screen, catalog.

## Scope and assumptions

- In scope: import and export plugins (Rhai), the plugin repository, the website, the app UI, trust and safety.
- Out of scope: new plugin types (TODO-0169, TODO-0013), paid plugins, themes, implementation.
- Assumptions: plugins stay free and open source; one maintainer reviews submissions; the number of plugins stays small (tens). Only the maintainer can confirm these.

## Requirements

| ID | Type | Requirement | Source |
|---|---|---|---|
| R1 | Gate | The app makes no network connection | `PHILOSOPHY.md`, Non-Negotiables |
| R2 | Gate | Security claims stay true | `PHILOSOPHY.md`, "Honest threat documentation" |
| R3 | Gate | A plugin still works as one local file, without the catalog | "No vendor lock-in"; plugins are local files today |
| R4 | Criterion | Easy for users: no file manager, no restart | Maintainer's request |
| R5 | Criterion | Easy for contributors | Maintainer's request |
| R6 | Criterion | Few moving parts and little maintenance | Principle 6 |

## Findings

### F1: The philosophy names this feature and rejects it

- "What we don't do: ... Plugin marketplaces or distribution platforms" (`PHILOSOPHY.md:108`).
- "The 'no plugin marketplaces' rule means no distribution, discovery, or hosting of plugins" (`PHILOSOPHY.md:272`). A website catalog is all three.
- The same rule is repeated in `docs/user-plugins/USER_PLUGIN_GUIDE.md:41` and `docs/BUILTIN_PLUGIN_GUIDE.md:42`. The first file is also written into each user's `plugins/` folder.
- Other principles support the idea: Principle 1 puts integrations in extensions, and Principle 4 asks for support of common journal formats. A niche importer such as toolittle fits a catalog better than the core.
- A boundary that keeps the intent: a static, curated list of free scripts. No accounts, ratings, payments, download counts or in-app store.

### F2: Installation and visibility are weak today

- Plugins load once, at startup (`src-tauri/src/lib.rs`, "Initialize plugin registry"). A new file needs a restart.
- A plugin that does not compile, or has no `@name` or `@type`, is skipped with a log warning only (`rhai_loader/mod.rs`, `load_plugins`). The user sees nothing.
- The header has only `@name`, `@type` and `@extensions` (`rhai_loader/metadata.rs`). There is no version, author, description or ID.
- The plugin ID is the file name. If a browser saves a second download as `name (1).rhai`, both load as different plugins.
- `parse_metadata` ignores unknown header keys, so new keys do not break older app versions.
- Custom fonts are a close precedent: file picker, import, list and delete in Preferences (`PreferencesCustomFontsSection.tsx`, `commands/fonts.rs`).

### F3: The sandbox has a gap

- `create_sandboxed_engine` starts from `Engine::new()` (`rhai_loader/runtime.rs`). In rhai 1.27.0 that installs `FileModuleResolver` (`src/engine.rs:310-317`). No code in this repository replaces it.
- So a script can use the Rhai `import` statement to load another `.rhai` file from disk. Absolute paths are accepted, and the path can be computed at run time (`src/module/resolvers/file.rs`, `get_file_path`; `src/eval/stmt.rs:837-855`). The extension is forced to `.rhai`, so it cannot read a journal.
- On Windows, a path such as `\\server\share\x` is absolute, so the open request goes to the operating system as a network path. An export plugin receives decrypted entries, and it could put text into that path. **This is a possible way to send journal text out.**
- Evidence level: read from the source of both projects. Not run, because a test needs a write probe and a network listener.
- A script can hide a failed `import` with `try`/`catch` and repeat it, so the exported file still looks normal.
- `Engine::new()` also leaves these on (found by the review, confirmed in the rhai source):
  - `sleep` blocks the thread and counts as one operation, so the operation limit does not stop it (`src/packages/lang_core.rs:137-166`). An import runs in a synchronous command, so one line can freeze the app.
  - `eval` runs text as code (`src/func/call.rs`). It lets a script hide its behavior from a reviewer.
  - `print` and `debug` write to the standard output (`src/engine.rs`). A plugin could put journal text in a terminal or a system log.
- Fix: the preferred way to remove `import` is Rhai's `no_module` feature, because a script with `import` then fails when it loads. The alternative, `DummyModuleResolver`, fails only when the statement runs ([Rhai book](https://rhai.rs/book/rust/modules/resolvers.html), checked 2026-12-22). Block `sleep` and `eval`; make `print` and `debug` silent. No plugin in this repository uses any of these. A user's private plugin could.
- Also missing: limits for array and map size, and for the size of a script file. Rhai adds up the map fields of all entries (`src/eval/data_check.rs`), so 5,000 entries with 8 fields count as 40,000. A limit that is too low breaks large journals.
- The risk is low today, because users install only scripts that they chose by hand. A public catalog changes that.

### F4: A perfect sandbox does not make a plugin safe

- An export plugin receives all exported entries in plain text and controls the output file. It can write an HTML or Markdown file with a remote image whose address contains journal text. The browser or viewer that opens the file then sends it.
- An import plugin sees only the selected file, but it can change or drop content, or add links.
- Technical checks cannot find all of this. Human review of short, readable scripts can. This is the main reason for a curated catalog instead of an open upload.
- Import plugins are a lower risk for confidentiality than export plugins, because they do not receive the journal. The app and the catalog should say so. They are not harmless: see F8.
- All header data (name, author, ID, version) is only a claim by the file. Any file can say that it is a newer version of an official plugin.

### F5: The website can do this with its current design

- The site is static HTML, made by generator scripts and served by nginx. A catalog generator fits the pattern of `generate-website-docs.mjs`.
- The privacy page says that the SourceForge badge is the only external resource the site loads (`website/privacy/index.html:109`). A page that reads GitHub live in the visitor's browser breaks that statement. Build-time generation does not.
- Website deployment is not automatic (`.github/workflows/indexnow.yml:16`). A new plugin becomes visible after a build and a deployment.

### F6: Automatic validation is possible in a separate repository

- `mini-diarium-core` is available as a tagged git dependency (`docs/decisions/2026-07-core-crate-distribution.md`). A small checker in the plugin repository can use the real loader, so a plugin that passes there also loads in the app.
- The git dependency can use a `tag` or a `rev`. The checker can start when the validation function is merged; it does not need an app release. The published plugins must still work in the released app.
- The website build needs a fixed copy of the plugin repository. `indexnow.yml` runs the same build in CI, so that copy must be available there too.
- The loader does not return errors today, only log lines. The in-app screen needs a "validate this script" function too, so one function serves both.

### F7: How a larger project does it

Obsidian moved in May 2026 to a community directory with automated review of each version, plus manual review for popular and reported plugins ([announcement](https://obsidian.md/blog/future-of-plugins/), read through search results on 2026-12-22, not in full). The useful lesson: review **each version**, not only the first submission. Fenmark has a much smaller attack surface and does not need the rest.

### F8: HTML from an import is not cleaned

- `import_entries` (`src-tauri/src/commands/import.rs`) removes only attachment and stored-image references. It stores the rest of the HTML as the plugin returned it. Markdown import is different: it uses DOMPurify (`src/lib/markdown.ts`).
- Print and PDF export put that HTML into the live app page (`export/html.rs`, `ExportOverlay.tsx`, `layer.innerHTML`). The content security policy blocks scripts and remote images there, but inline styles are allowed, so an imported `<style>` can change the app's appearance.
- Remote images and misleading links stay in the entry and can become active in an exported file.
- `convert_to_entries` does not check that a date is a valid `YYYY-MM-DD`.
- The built-in importers use the same `import_entries` path. This is worth fixing without the catalog.

### F9: Reload without a restart needs a small redesign

- `lock_registry` recovers the registry after a plugin panic. Its reason is that plugins are registered only once. A reload must therefore build a complete new registry first, and then replace the old one in one step.
- The commands hold the registry lock while a script runs. An install during a long export would wait.
- The Import and Export dialogs load their plugin lists once, when they are created. They must refresh after an install or a removal.

## Proposals

| | R1 no network | R2 honest claims | R3 local files | R4 users | R5 contributors | R6 simple |
|---|---|---|---|---|---|---|
| P0: status quo | ✓ | ✗ until F3 is fixed | ✓ | ✗ | ~ | ✓ |
| P1: in-app screen only | ✓ | ✓ with fix | ✓ | ~ | ~ | ✓ |
| **P2: P1 + separate repository, website built from it** | ✓ | ✓ with fix | ✓ | ✓ | ✓ | ~ |
| P3: P1 + catalog folder in the main repository | ✓ | ✓ with fix | ✓ | ✓ | ~ | ✓ |

Screened out:

- **In-app store that downloads plugins:** fails R1.
- **Website that reads the repository live in the browser:** contradicts the privacy page (F5), and shows a merged file before the maintainer publishes it.

### Recommendation: P2, in stages

A separate repository suits contributors: a small checkout, a short README and no app CI, changelog or coverage gates. It also lets plugins change without an app release. P3 has fewer parts and is the better choice if few outside contributions are expected.

```
contributor --PR--> plugin repo --checks + human review--> merged
                                                             |
                                    website build (pinned commit)
                                                             v
user's browser <--download .rhai-- fenmark.app/plugins/
      |
      v
Fenmark: Preferences > Plugins > Install from file   (no network)
```

**Plugin repository.** One folder for each plugin: the script, a README (supported layout, limits) and a small, invented sample file with the expected result. The metadata stays **in the script header**, because the user receives only that file. A second metadata file would become different over time; the website index is generated from the headers.

New header keys: `@id`, `@version`, `@author`, `@description`, `@homepage`, `@min_app_version`. All are optional for local scripts and required in the catalog.

**Website.** `/plugins/` lists the plugins with type, version, author, description, and links to the source and the README. It is built from a pinned commit of the repository, so publishing is a deliberate step. The download is one `.rhai` file, served from `fenmark.app`, not from GitHub. The page shows the minimum app version clearly, because older apps ignore `@min_app_version`.

**App.** A "Plugins" tab in Preferences:

- A list of built-in and installed plugins: name, type, version, author, file extensions. Plugins that failed to load appear with the reason.
- "Install from file...": check the script, show its details, ask for confirmation, copy it, reload. No restart.
- An existing `@id` gives a neutral question, "Replace the installed plugin (1.0) with this file (1.1)?", instead of a duplicate. A file with the same ID but another type is refused; the user must remove the old plugin first. Otherwise an import plugin could become an export plugin.
- The details have the label "Declared by this file, not verified by Fenmark", and the user can view the script before the installation.
- `@id` allows only lowercase letters, digits and hyphens, and cannot look like a built-in ID. A script without `@id` keeps its file name as its ID. Duplicate IDs appear as load errors.
- The screen works when the journal is locked, because plugins belong to the app, not to a journal.
- "Remove" (not for built-in plugins) and "Open plugins folder". The opener shows the parent of the path that it gets, and it may not work on Flatpak (TODO-0177).
- "Find more plugins", which opens the website in the system browser. The philosophy already allows this for help links. Use `openUrlSuppressingFocusLoss`, or the focus-loss lock can lock the journal.
- A clear warning for export plugins: "This plugin can read every entry that you export."

The manual copy into the folder continues to work.

**What this cannot do.** The app cannot tell the user that an update exists, because that needs the network. The user compares the version in the app with the website.

### Stress test

| Failure | How we see it | Recovery |
|---|---|---|
| A harmful plugin passes review | A report | Remove it from the site. **Installed copies cannot be recalled**; publish a notice on the website, in the changelog and in the in-app release notes. A blocked list can come only with an app release |
| The maintainer has no time for reviews | Open PRs | Publish nothing new; the current catalog still works |
| An app update breaks plugins | The repository's checks against the new core version | Fix the plugin, or raise `@min_app_version` |
| A plugin is good for one layout only (toolittle was made from one real file) | User reports | The README states what was tested; samples in the checks |

### Order of work

| Step | TODO | Content | Needs |
|---|---|---|---|
| 1 | TODO-0184 | Sandbox fix (F3) | - |
| 2 | TODO-0185 | Clean imported HTML, check dates (F8) | - |
| 3 | TODO-0186 | Policy: `PHILOSOPHY.md`, `SECURITY.md`, guides, decision record | - |
| 4 | TODO-0187 | Core: header keys, validation, install, remove, reload (F9) | 0184 |
| 5 | TODO-0188 | Preferences > Plugins screen | 0187 |
| 6 | TODO-0189 | Plugin repository, checker, contribution rules | 0184, 0185, 0186, 0187 |
| 7 | TODO-0190 | Website catalog page, and the link from the app | 0188, 0189 |

The `security-stance` skill asks for threat modelling before hot reload. A reload only after an explicit install or remove is much narrower than watching the folder. The plan for TODO-0187 must confirm this.

Each stage can be stopped without harm to the earlier ones. To go back on the catalog, remove the page; installed plugins continue to work.

### Coordination

- TODO-0183 is implemented, but not on `master` (2026-12-22). Merge `origin/feat/toolittle-tagebuch-import`: it has only the importer commit `88bad6e1`. The **local** branch with the same name has one more commit (`4e81845e`) with an older version of this document and of TODO-0184; do not merge that commit.
- Clarification from the person who requested the importer (2026-12-22): the entry text on the correct calendar date is enough. Weather symbols and formatting are optional. So entry boundaries, dates, entry count and text decide if the importer is ready; the formatting that it already keeps is a bonus.
- Limit of the evidence: the only real sample was saved again with Word. Direct toolittle exports are not verified, and the catalog entry must say so.
- The toolittle script becomes the first catalog entry. Its tests read the script from `docs/user-plugins/`, so a later move must include them.
- TODO-0169 adds an `insert` plugin type. Agree on the header keys before either one ships.

## Decisions (maintainer, 2026-12-22)

| ID | Decision | Answer |
|---|---|---|
| D1 | Change the "no plugin marketplaces" rule? | Yes. The edit is part of TODO-0186. Proposed text: "No in-app store, open uploads, accounts, payments, ratings or download tracking. A curated catalog of free, open-source journaling plugins on the website is allowed: every version is reviewed as source code, each plugin is a local file that works without the catalog, and the app never connects to it." |
| D2 | Separate repository or a folder in the main one? | Separate repository |
| D3 | Which plugin types from the start? | All types. Every plugin goes through a pull request like regular code; no unchecked code enters the repository |
| D4 | Sandbox fix now, as its own task? | Yes: TODO-0184 |
| D5 | Allow plugins from outside the catalog? | Yes, with the same confirmation screen |

Consequences of D3 for the plan:

- The default branch of the plugin repository is protected: no direct push, checks must pass, and the maintainer approves each pull request.
- Updates to an existing plugin get the same review as a new plugin.
- Review checklist for export plugins: the output contains no remote content, script, form, redirect or spreadsheet formula that the plugin adds and that can send data (F4).
- Review checklist for import plugins: clean HTML, valid dates, no added links.
- For all plugins: readable code, a unique `@id`, and a folder name that matches it.

## Unverified

- The Windows network path in F3 was not run: it needs a write probe with the maintainer's consent.
- Interest from contributors is unknown. Only real submissions can show it; this is one more reason to build the in-app screen first.

## Review disposition

Reviewer: Gemini 4 Neon, read-only, 2026-12-22. Verdict: revise. The reviewer supported P2 and D1-D5. The claims below were checked against the code before they were accepted.

| ID | Severity | Finding | Decision | Change |
|---|---|---|---|---|
| H1 | High | `sleep`, `eval`, `print` and late `import` failure are not covered | Accepted | F3, TODO-0184 |
| H2 | High | Imported HTML is not cleaned; dates are not checked | Accepted. The impact is limited by the content security policy | F8, TODO-0185 |
| H3 | High | Reload conflicts with the registry lock and the dialogs | Accepted | F9, TODO-0187, TODO-0188 |
| H4 | High | Header data can be false; ID and type rules are missing | Accepted, except the SHA-256 display. The hash and the file would come from the same website, so a match does not prove that the file is safe | F4, App design, TODO-0187 |
| M1 | Medium | Size limits can break large journals; script size has no limit | Accepted | F3, TODO-0184 |
| M2 | Medium | The policy text is not precise; more files repeat old claims | Accepted. The reported wrong line number is not an error: line 41 is correct on the branch `feat/toolittle-tagebuch-import`; on `master` it is line 37 | D1, TODO-0186 |
| M3 | Medium | Details of the in-app screen are missing | Accepted | App design, TODO-0187, TODO-0188 |
| M4 | Medium | Checklist too narrow; hidden dependencies; split the stages | Accepted, except the need for a release tag: the decision record also allows a `rev` | F6, order of work, D3 |
| L1-L4 | Low | Print is not in the registry; `@min_app_version` on old apps; notice channels; TODO-0184 wording | Accepted | App design, stress test, TODO-0184, TODO-0188 |

No High finding is open in this document. The fixes themselves are open as TODO items.
