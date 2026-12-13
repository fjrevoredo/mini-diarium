# Exploration: Automatic "context line" (weather, season, location, time) as a plugin

- Status: v2, decided (2026-12-09)
- Question: Can Fenmark add a line like `🌡︎ 37°F · Clear · Fall · Springfield, MO · 17:43` to an entry, and can a Rhai plugin do it?
- Started from: a user email (2026-12-09). He wrote his own script that makes this line and asks if Fenmark can add it automatically, with meteorological seasons.

## Resume here

- Where we stopped: D1-D3 decided by the maintainer on 2026-12-09. TODO-0169 created. No reply about this part has been sent to the user.
- Open decisions: none.
- Next step: send the reply to the user; later, plan TODO-0169 with `manual-planning`.

## Scope and assumptions

- Intent: decide what to tell the user, and whether this becomes a feature (plugin or built-in).
- In scope: the four parts of the line (weather, season, location, time), the current Rhai plugin system, the no-network rule, TODO-0013.
- Out of scope: implementation, UI design detail.
- Assumptions:
  - The user wants the line inserted at the cursor on demand (like the timestamp), not on every day open. — Only the user knows. — Ask him if we follow up.
  - "Springfield, MO" is his fixed home location, not a live GPS position. — Only the user knows. — Same.

## Summary

A plugin can do **season, time and a fixed location**, but only after we add a new plugin type. Today plugins can only import and export. **Weather is not possible inside Fenmark** in any form: it needs a network call, and "no network" is a non-negotiable. A live location has the same problem. The weather can only come from outside: the user's own script, then paste.

## Findings

### F1: Plugins today are import and export only

- `@type` is `import` or `export`; there is no other type (`crates/mini-diarium-core/src/plugin/rhai_loader/metadata.rs:6`).
- Import gives entries to the DB; export gives a file. No plugin output reaches the editor (`website/docs-src/06-plugins.md`, "Rules and Limitations").
- So no current plugin can insert text at the cursor. A new plugin type and a new UI entry point are needed.

### F2: The sandbox has no network, no files, and only UTC time

- Host functions: `parse_json`, `count_words`, `now_rfc3339`, `html_to_markdown` (`plugin/rhai_loader/runtime.rs:18-36`).
- `now_rfc3339` returns **UTC** (`chrono::Utc::now()`, `runtime.rs:30-32`). A script cannot get the local time or the time zone today, so even "17:43" is not possible without a new host function.
- No file system and no network access (`06-plugins.md`; diagram `plugins-sandbox-boundary.svg`).

### F3: Weather and live location conflict with a non-negotiable

- "Fenmark never initiates any network connection" (`PHILOSOPHY.md:165`). The rule is checked at dependency level: no HTTP crate in either `Cargo.toml` (`PHILOSOPHY.md:225`, `scripts/check-no-network.ps1`).
- Weather always needs an online service. A plugin host function for HTTP would add an HTTP crate and break the check. This is not a design choice we can relax for plugins.
- Live location: the OS location API on a desktop usually resolves Wi-Fi positions through an online OS service, and the name "Springfield, MO" needs reverse geocoding (online, or a large offline gazetteer). Both are out of scope for the same reason, and they also add a permission prompt.
- A plugin that reads a file written by the user's script (for example `weather.txt`) would need a file-read host function. That opens the sandbox. Not recommended.

### F4: Season, time and a fixed location are easy offline

- Meteorological seasons are fixed by month: Dec-Feb winter, Mar-May spring, Jun-Aug summer, Sep-Nov fall (northern hemisphere). The southern hemisphere shifts by six months. The only input is the hemisphere (one setting).
- Local time in 12-hour or 24-hour format: same logic as `TimestampOverlay.tsx`; ties in with TODO-0168 (time format override).
- A fixed location is a user-entered text. It is user content, so the storage must follow the plaintext rule (see the templates exploration, F4).

### F5: Related work already exists

- **TODO-0013 "Text input extension point"**: a plugin interface for alternative entry methods that hands content into the editor, with capability boundaries and a permission model (`docs/todo/TODO.md`). An "insert" plugin type is a small first slice of it.
- **Templates exploration** (`docs/explorations/2026-12-06-entry-templates-and-backup-control.md`, R3): a toolbar button that inserts a daily-headings template. Placeholders such as `{season}` or `{time}` inside a template are a second way to get this line.

## Options compared

| Option | How it works | Weather | Season / time / fixed location | Cost | Fit |
|---|---|---|---|---|---|
| A. New Rhai **insert** plugin type | `@type: insert`, `fn insert(ctx)` returns plain text. Host gives `ctx` (local date, local time, UTC offset). Toolbar button lists insert plugins, like the timestamp popup. | No | Yes (the script computes the season; location is a string in the script) | Medium: new type, new command, toolbar UI, docs, tests | Good. First slice of TODO-0013. Power users can write any line format. |
| B. Built-in **placeholders** in templates | Template text may hold `{date}`, `{time}`, `{season}`; filled at insert time | No | Yes | Small, if templates (R3) ship first | Good for most users; no scripting. Depends on the templates work. |
| C. **Paste** from the user's script | His script makes the line and copies it to the clipboard; he pastes it | Yes | Yes | None | Works today. The network call stays outside Fenmark. |
| D. HTTP or file-read host function for plugins | Plugin fetches weather or reads a file | Yes | Yes | Medium | **Rejected**: breaks the no-network non-negotiable (HTTP) or the sandbox (file read). |

## Risks and unknowns

- Plugin output into the editor is a new trust path. Plain text only (no HTML) keeps the WebView safe; inserting HTML would need sanitizing. — Decide in D3.
- A plugin-only feature helps few users; most will not write Rhai. — Consider B for the common case.
- The UTC-only `now_rfc3339` is a gap for import and export plugins too (they cannot write local times). — A `now_local()` host function would help all plugin types.

## Recommended direction

Tell the user now: weather will not come into Fenmark, because Fenmark never goes online; his script plus paste is the right way for the weather part. For the offline parts, prefer **A** as the first slice of TODO-0013 (an "insert" plugin type with plain-text output and a local-time context). It gives him exactly his own line format, minus the weather. Keep **B** in view for the templates work, so non-scripting users get `{season}` and `{time}` too.

## Decisions

| ID | Question | Recommended | Maintainer answer |
|---|---|---|---|
| D1 | Which direction: A (insert plugin), B (template placeholders), both, or only C (paste, no feature)? | A now as TODO-0013 slice; B with templates | A: a plugin for the offline parts (2026-12-09) |
| D2 | Add a `now_local()` (or `ctx.local_time`) host function for all plugin types? | Yes | Yes: `now_local()` for all plugin types, plus a `ctx` map (local date, time, hour, month, UTC offset) for insert plugins (2026-12-09) |
| D3 | Insert plugins return plain text only, or also HTML? | Plain text only | Plain text only; `\n` splits into paragraphs. A small fixed format set may come later (2026-12-09) |

## Next steps

- [x] Maintainer decides D1-D3 (2026-12-09).
- [ ] Send the reply to the user (no promise of a date; weather is a firm no).
- [x] Make a TODO: TODO-0169 (2026-12-09).
- [ ] Plan TODO-0169 with `manual-planning`.

## Sources

- `crates/mini-diarium-core/src/plugin/rhai_loader/runtime.rs` — sandbox limits and host functions (checked 2026-12-09)
- `crates/mini-diarium-core/src/plugin/rhai_loader/metadata.rs` — plugin types (checked 2026-12-09)
- `website/docs-src/06-plugins.md` — user-facing plugin rules (checked 2026-12-09)
- `PHILOSOPHY.md` lines 38, 165, 225, 272 — no-network rule and its enforcement (checked 2026-12-09)
- `docs/todo/TODO.md` — TODO-0013, TODO-0168 (checked 2026-12-09)
- `docs/explorations/2026-12-06-entry-templates-and-backup-control.md` — templates R3, storage rule F4 (checked 2026-12-09)
