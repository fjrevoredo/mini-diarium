# ADR: Plugin Catalog on the Website

**Status:** Accepted
**Date:** 2026-12-22
**Related:** TODO-0186 (this ADR); TODO-0184 and TODO-0185 (safety fixes); TODO-0187 to TODO-0190 (implementation); [exploration](../explorations/2026-12-22-plugin-catalog-and-in-app-plugin-management.md).

## Context

`PHILOSOPHY.md` ruled out "plugin marketplaces or distribution platforms". To install a plugin, a user had to find a script, copy it into a folder and restart the app. Niche formats belong in plugins and not in the core, but users could not find them.

The rule is a scope rule, not a non-negotiable. "No network access" is a non-negotiable and does not change.

## Decision

| ID | Question | Decision |
|---|---|---|
| D1 | Rule on marketplaces | No in-app store, open uploads, accounts, payments, ratings or download tracking. A curated catalog of free, open-source journaling plugins on the website is allowed: every version is reviewed as source code, each plugin is a local file that works without the catalog, and the app never connects to it. |
| D2 | Where the plugins are | A separate public repository: [fenmark-plugins](https://github.com/fjrevoredo/fenmark-plugins) |
| D3 | Which plugin types | All types. Each new plugin and each update goes through a pull request with passing checks and the maintainer's approval |
| D4 | Sandbox gaps | Fix them first, as a separate task (TODO-0184) |
| D5 | Plugins from outside the catalog | Allowed, with the same confirmation screen |

The website is the catalog. It is generated from a snapshot of one commit of the plugin repository, which is stored in this repository (`website/plugins-src/`), so a new plugin version is public only after a commit here. The user's browser downloads one `.rhai` file, and the app installs that local file. A link in the app can open the catalog page in the system browser.

## Alternatives rejected

- **In-app store that downloads plugins:** needs a network connection from the app.
- **Website that reads the repository in the visitor's browser:** contradicts the privacy page, and shows a file before the maintainer publishes it.
- **Catalog folder in the main repository:** contributors would need the app's CI, changelog and coverage rules, and plugins would change only with this repository.

## Consequences

- Review is the main protection. The sandbox cannot stop an export plugin that writes harmful content into its output (`SECURITY.md`, "Plugins").
- Installed copies of a harmful plugin cannot be recalled. The reaction is to remove it from the site and publish a notice.
- The app cannot report updates. The user compares the installed version with the website.
- The catalog can be removed without harm: installed plugins continue to work.
