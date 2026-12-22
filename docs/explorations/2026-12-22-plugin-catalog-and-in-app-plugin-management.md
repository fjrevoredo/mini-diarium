# Exploration: Public plugin catalog and in-app plugin management

- Status: v2, decided (2026-12-22)
- Question: Can Fenmark have (1) a plugin repository that the website shows as a public catalog and (2) an in-app screen to install and manage plugins, without a conflict with the philosophy?
- Origin: the maintainer's request, while TODO-0183 (toolittle Tagebuch import) showed how clumsy the manual installation is.

## Resume here

- Where we stopped: the maintainer decided D1-D5 on 2026-12-22. TODO-0184 (sandbox fix) created. Nothing is implemented.
- Open decisions: none.
- Next step: do TODO-0184. Then change the policy text, and plan the in-app screen and the catalog with `manual-planning` (no TODO items exist for these yet).

## Summary

Viable, with one condition: **the app must never connect to the catalog.** The website is the catalog, the user's browser downloads the file, and the app installs a local file. No non-negotiable is violated.

Two things must happen first:

1. **A policy change.** `PHILOSOPHY.md` rules out "plugin marketplaces or distribution platforms" by name. This is a scope rule, not a non-negotiable, but the maintainer must change it deliberately.
2. **A sandbox fix.** The documented "no file system access, no network access" is not fully true today (F3).

The in-app screen has value without the catalog. The catalog has little value without the in-app screen. So the order is: sandbox fix, in-app screen, catalog.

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
- Fix: replace the resolver with Rhai's `DummyModuleResolver`, which makes every `import` fail ([Rhai book](https://rhai.rs/book/rust/modules/resolvers.html), checked 2026-12-22), and add a test. No plugin in this repository uses `import`. A user's private plugin could.
- Also missing: limits for array and map size. A bad script can use much memory. This is a stability risk, not a leak.
- The risk is low today, because users install only scripts that they chose by hand. A public catalog changes that.

### F4: A perfect sandbox does not make a plugin safe

- An export plugin receives all exported entries in plain text and controls the output file. It can write an HTML or Markdown file with a remote image whose address contains journal text. The browser or viewer that opens the file then sends it.
- An import plugin sees only the selected file, but it can change or drop content, or add links.
- Technical checks cannot find all of this. Human review of short, readable scripts can. This is the main reason for a curated catalog instead of an open upload.
- Import plugins are clearly lower risk than export plugins. The app and the catalog should say so.

### F5: The website can do this with its current design

- The site is static HTML, made by generator scripts and served by nginx. A catalog generator fits the pattern of `generate-website-docs.mjs`.
- The privacy page says that the SourceForge badge is the only external resource the site loads (`website/privacy/index.html:109`). A page that reads GitHub live in the visitor's browser breaks that statement. Build-time generation does not.
- Website deployment is not automatic (`.github/workflows/indexnow.yml:16`). A new plugin becomes visible after a build and a deployment.

### F6: Automatic validation is possible in a separate repository

- `mini-diarium-core` is available as a tagged git dependency (`docs/decisions/2026-07-core-crate-distribution.md`). A small checker in the plugin repository can use the real loader, so a plugin that passes there also loads in the app.
- The loader does not return errors today, only log lines. The in-app screen needs a "validate this script" function too, so one function serves both.

### F7: How a larger project does it

Obsidian moved in May 2026 to a community directory with automated review of each version, plus manual review for popular and reported plugins ([announcement](https://obsidian.md/blog/future-of-plugins/), read through search results on 2026-12-22, not in full). The useful lesson: review **each version**, not only the first submission. Fenmark has a much smaller attack surface and does not need the rest.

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

**Website.** `/plugins/` lists the plugins with type, version, author, description, and links to the source and the README. It is built from a pinned commit of the repository, so publishing is a deliberate step. The download is one `.rhai` file.

**App.** A "Plugins" tab in Preferences:

- A list of built-in and installed plugins: name, type, version, author, file extensions. Plugins that failed to load appear with the reason.
- "Install from file...": check the script, show its details, ask for confirmation, copy it, reload. No restart.
- An existing `@id` gives an "Update 1.0 to 1.1" question instead of a duplicate.
- "Remove" and "Open plugins folder".
- "Find more plugins", which opens the website in the system browser. The philosophy already allows this for help links.
- A clear warning for export plugins: "This plugin can read every entry that you export."

The manual copy into the folder continues to work.

**What this cannot do.** The app cannot tell the user that an update exists, because that needs the network. The user compares the version in the app with the website.

### Stress test

| Failure | How we see it | Recovery |
|---|---|---|
| A harmful plugin passes review | A report | Remove it from the site. **Installed copies cannot be recalled**; publish a notice. A blocked list can come only with an app release |
| The maintainer has no time for reviews | Open PRs | Publish nothing new; the current catalog still works |
| An app update breaks plugins | The repository's checks against the new core version | Fix the plugin, or raise `@min_app_version` |
| A plugin is good for one layout only (toolittle was made from one real file) | User reports | The README states what was tested; samples in the checks |

### Order of work

1. **Sandbox fix** (small): F3, tests, and a check of the public claims. Worth doing even if the rest is rejected.
2. **Policy** (small): change the philosophy text and the two guides; add a decision record; describe plugin trust in `SECURITY.md`.
3. **In-app screen** (medium): header keys, validation, install, remove, reload, UI, translations, tests, user documentation.
4. **Catalog** (medium): repository, checker, contribution rules, website page. Start with the two official scripts.

The `security-stance` skill asks for threat modelling before hot reload. A reload only after an explicit install or remove, under the existing registry lock, is much narrower than watching the folder. The plan must confirm this.

Each stage can be stopped without harm to the earlier ones. To go back on stage 4, remove the page; installed plugins continue to work.

### Coordination

- TODO-0183 can finish as it is. Its script becomes the first catalog entry. Its tests read the script from `docs/user-plugins/`, so a later move must include them.
- TODO-0169 adds an `insert` plugin type. Agree on the header keys before either one ships.

## Decisions (maintainer, 2026-12-22)

| ID | Decision | Answer |
|---|---|---|
| D1 | Change the "no plugin marketplaces" rule? | Yes. Proposed text: "No in-app store, accounts, payments or ratings. A curated catalog of free, open-source plugins on the website is allowed; the app never connects to it." The exact `PHILOSOPHY.md` edit still needs approval |
| D2 | Separate repository or a folder in the main one? | Separate repository |
| D3 | Which plugin types from the start? | All types. Every plugin goes through a pull request like regular code; no unchecked code enters the repository |
| D4 | Sandbox fix now, as its own task? | Yes: TODO-0184 |
| D5 | Allow plugins from outside the catalog? | Yes, with the same confirmation screen |

Consequences of D3 for the plan:

- The default branch of the plugin repository is protected: no direct push, checks must pass, and the maintainer approves each pull request.
- Updates to an existing plugin get the same review as a new plugin.
- The review checklist has a specific item for export plugins: no remote images, links or scripts in the output (F4).

## Unverified

- The Windows network path in F3 was not run: it needs a write probe with the maintainer's consent.
- Interest from contributors is unknown. Only real submissions can show it; this is one more reason to build the in-app screen first.
