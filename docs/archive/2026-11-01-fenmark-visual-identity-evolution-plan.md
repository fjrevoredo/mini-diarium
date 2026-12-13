# Fenmark visual identity evolution

## Metadata

- Plan Status: COMPLETED
- Archived: 2026-12-13. Implemented as TODO-0159 and released in 0.8.0. The task statuses below were not updated during the work.
- Plan Format: manual-planning v2.1.0
- Template: milestoned
- Tracking: untracked (locally excluded)

## Status Legend

- Plan Status values: DRAFT, QUESTIONS PENDING, READY FOR APPROVAL, APPROVED, IN PROGRESS, COMPLETED, BLOCKED
- Task/Milestone Status values: TO BE DONE, IN PROGRESS, COMPLETED, BLOCKED, SKIPPED

## Resume

<!--
The session handover. Written only by `plan-status.py <plan> resume`.
-->

- Updated: never
- State: not started
- Green / Red: not run
- Next runnable: 1.1, 1.2, 1.3 (concept work may start before the rename ships; see Hard constraint 1)
- Live environment: none
- Next IDs: 1.1; DEC-001
- Risks: none
- Stop: ask — waiting for plan approval

## Context For A Clean Session

The app was renamed from "Mini Diarium" to **Fenmark** (display name only) because the developer
of Diarium asked for it (TODO-0155, plan `docs/plans/2026-09-20-mini-diarium-display-name-rebrand-plan.md`).
A design exploration on 2026-11-01 compared three options for the visual identity:
(A) keep everything, (B) evolve the current logo, (C) make a full new identity. The user chose
**B**. This plan does B.

What B means, in one list:

- Keep the book silhouette and the two colours, black `#000000` and gold `#F5C94D`.
- Redraw the book on a clean geometric grid. The current master is hand-traced: its corners
  and stroke widths are uneven (visible at large sizes).
- Add one small "mark" detail that connects to the name (Fen**mark**), for example a gold
  bookmark ribbon. It must stay readable at 32 px.
- Make a Fenmark wordmark from an OFL-licensed font, converted to SVG paths (no font file is
  ever loaded at runtime).
- Define lockups (icon only; icon + wordmark) and write brand rules in `docs/DESIGN_SYSTEM.md`.
- Keep the app's blue interactive colour. The WCAG reason for it does not change.

Decisions taken in the exploration (do not re-open them):

- The rename does not require a visual change. Diarium's icon is a blue-violet gradient with a
  white calendar and quill outline (checked on `diariumapp.com`, 2026-11-01); ours is a flat
  black and gold book. The visuals are already distinct.
- Avoid marsh, reed, water or medieval imagery. A web search for "Fenmark" is full of Tolkien
  results (a marsh in Rohan); such imagery makes that link stronger
  (`docs/explorations/2026-09-20-rebrand-name-shortlist.md`, Round 5).
- Gold must stay the brand colour: it keeps the most visual distance from Diarium's blue.

User answers on 2026-11-01:

- The agent draws the artwork as hand-written SVG and presents concepts; the user picks.
- The visual update ships in a release **after** the first Fenmark release, not with it.

- Repository: `D:\Repos\mini-diarium`. Written on branch `rebrand/fenmark` at `317af7a`
  (rename work still uncommitted). Execute on `master` after `rebrand/fenmark` is merged
  (trunk-based; see Hard constraint 1).
- Stack: SolidJS + Vite + UnoCSS (frontend), Rust/Tauri v2 (backend), static HTML website,
  Windows 11 dev machine. Route `bun` commands through PowerShell or
  `MSYS_NO_PATHCONV=1 cmd.exe /c "..."` (root `CLAUDE.md` → Execution Environment; plain
  `cmd.exe /c` from Git Bash silently no-ops).
- Exact commands:
  - Type-check: `cmd.exe /c bun run type-check`
  - Lint: `cmd.exe /c bun run lint`
  - Frontend tests: `cmd.exe /c bun run test:run`
  - Build: `cmd.exe /c bun run build`
  - Backend tests: `cargo test --workspace` (no Rust change is planned; run in pre-flight only)
  - Icon regeneration: `cmd.exe /c bun run tauri icon public/logo-transparent.svg`
  - Website static build (PowerShell tool directly): `bun run website:build-static`
  - Full gate: `cmd.exe /c bun run pre-commit`
- Tools for artwork, used from the scratchpad only (never committed):
  - Font to paths: `uv run --with fonttools python -I <script> <font> <out.svg>`
  - SVG to PNG preview: Microsoft Edge headless
    (`msedge --headless --disable-gpu --screenshot=<out.png> --window-size=W,H <file.svg>`) or
    the `update-app-icons` output PNGs viewed with the Read tool.

### Repository facts

| Fact | Value | How it was verified |
| --- | --- | --- |
| Logo master | `public/logo-transparent.svg`, 1024×1024, two fills `#000000` (cover) and `#F5C94D` (pages), no text | `head -c 1500 public/logo-transparent.svg`; `docs/DESIGN_SYSTEM.md` §Logo (line ~14) |
| Book occupies about x 131–891, y 89–935 of the 1024 canvas | path coordinates in the master | `public/logo-transparent.svg` first path |
| Website logo copy is byte-identical to the master | same md5 `2e8dfbac…` | `md5sum public/logo-transparent.svg website/assets/logo.svg` |
| `src/assets/logo.svg` is the **SolidJS** logo, used as the Vite favicon | `index.html:7` `<link rel="icon" href="/src/assets/logo.svg">` | `head -c 400 src/assets/logo.svg` (blue `#76b3e1` gradient) |
| In-app logo uses | `JournalPicker.tsx:247`, `PasswordCreation.tsx:69`, `PasswordPrompt.tsx:181`, `AboutOverlay.tsx:58`, all `<img src="/logo-transparent.svg" class="h-16 w-16 rounded-xl">` | Grep `logo-transparent` |
| README logo | `README.md:3` uses `public/logo-transparent.svg` at width 128 | Grep |
| Platform icons | All of `src-tauri/icons/` (ICO, ICNS, PNG sizes, Square*Logo, StoreLogo, iOS, Android) come from one `tauri icon` run | `.agents/skills/runbooks/skills/update-app-icons/ENTRY.md` |
| MSIX tiles are copied from `src-tauri/icons` | `scripts/build-msix.ps1:82,154-168` | Grep |
| Flatpak icons are copied from `src-tauri/icons` | `flatpak/io.github.fjrevoredo.mini-diarium.yml:83-85` (32, 128, 256) | Grep |
| Website favicons | `website/favicon.ico`, `favicon-16x16.png`, `favicon-32x32.png`, `favicon-128x128.png`, `apple-touch-icon.png`; generator not in repo | `ls website/` |
| OG card has two sources that disagree | `website/assets/og-cover.svg` (tracked) and `og-cover.png`, which `scripts/generate-website-assets.cmd:24-38` draws with System.Drawing and a **placeholder logo** (gold circle + dark square), not the book | `sed -n 26p scripts/generate-website-assets.cmd` |
| `generate-website-assets.cmd` needs `C:\youtube-dl\ffmpeg.exe` before it reaches the OG step | `scripts/generate-website-assets.cmd:6-12` | Read |
| Website nav brand | `<img src="…/assets/logo.svg" class="nav-logo" width="28">` + plain text "Fenmark" in `.nav-brand` | `website/index.html:245-248`, `scripts/generate-website-docs.mjs:404-407`, `scripts/generate-website-blog.mjs:280`; hand-written pages `website/{compare,donate,encrypted-journal,newsletter,privacy}/index.html` |
| Website palette | `--accent: #F5C94D`, `--bg: #0e0e0e`, `--text: #f0ede6` | `docs/DESIGN_SYSTEM.md` §CSS Custom Properties |
| Unused UnoCSS `primary` scale | `uno.config.ts:66-77` (`primary-500: #0ea5e9`); no `primary-<n>` class in `src/` | `grep -rln -E "\bprimary-[0-9]" src` prints nothing |
| `update-app-icons` runbook is stale | lists only `PasswordPrompt` and `PasswordCreation`; omits `JournalPicker`, `AboutOverlay`, `website/assets/logo.svg`, favicons, OG card; says "dark background" but the master is transparent | Read ENTRY.md |
| CHANGELOG exists | `CHANGELOG.md` at repo root | `ls CHANGELOG.md` |

### Hard constraints

1. **Do not merge any Milestone 3+ change before the first Fenmark release tag exists.** The user
   decided the visual update ships after the rename. Merging earlier puts two changes in one
   release and users lose both the known name and the known icon at once. Milestone 1 and 2 work
   lives in the scratchpad and `docs/brand/` drafts, so it may start earlier.
2. **The logo master stays a 1024×1024 square SVG with exactly two fills, `#000000` and
   `#F5C94D`, no gradients, no text.** `tauri icon` needs a square source; the design system,
   website accent and OG card depend on the two colours.
3. **No `<text>` element and no font reference in any committed brand SVG.** A font reference
   renders differently on each OS or needs a font load; a font load breaks the offline and
   privacy principles (`docs/DESIGN_SYSTEM.md` §Typography).
4. **Keep every file name in `src-tauri/icons/`.** `scripts/build-msix.ps1` and the Flatpak
   manifest copy those names; a renamed file breaks the MSIX build and the Flathub build.
5. **Do not touch the app's interactive blue, gray scale, amber or pink tokens.** The WCAG
   reasons in `docs/DESIGN_SYSTEM.md` still hold; changing them is Proposal C, which was rejected.
6. **No marsh, reed, water or medieval imagery, and no serif/blackletter wordmark** — it pulls the
   brand toward the Tolkien association.
7. **The agent never runs `git commit`.** Each `Commit:` step means: stage nothing, propose the
   message, and let the user commit (user rule, project memory "No Autonomous Commits").

## Goal

The Fenmark brand has one clean, geometric logo master (the same black-and-gold book with a
small "mark" detail), an outlined Fenmark wordmark and two lockups. Every platform icon, the
website favicons, nav and OG card, and the in-app logo come from these masters, and
`docs/DESIGN_SYSTEM.md` documents the rules, so the brand looks the same on every OS.

## Scope

- Three logo concepts and three wordmark candidates, with a preview sheet; user picks.
- New `public/logo-transparent.svg` master (same path, same contract).
- Brand masters in `docs/brand/`: wordmark (light and dark), horizontal lockup (light and dark),
  and a short `docs/brand/README.md` (font, licence, construction).
- Regenerated `src-tauri/icons/` and `website/assets/logo.svg`, website favicons and
  apple-touch icon.
- OG card: `og-cover.svg` becomes the single source with the real logo and the outlined
  wordmark; `og-cover.png` is rasterised from it; `generate-website-assets.cmd` follows.
- Website nav brand uses the lockup image in place of the plain text.
- Vite favicon fix (`index.html:7` points at the SolidJS logo).
- `docs/DESIGN_SYSTEM.md` brand section; removal of the unused `primary` scale; refreshed
  `update-app-icons` runbook; CHANGELOG entry; TODO entry.

## Non-Goals

- Any change to the app palette, interactive colour, or UI typography.
- An in-app wordmark (the sidebar `<h2>` and auth screens keep system-font text).
- macOS squircle padding for `icon.icns` (existing behaviour, separate concern).
- New store screenshots or Partner Center / Flathub listing images; listed as follow-up only
  if a current screenshot shows the logo (Task 3.6 checks).
- Per-post OG images (deferred in `docs/seo/action-plan.md`).
- Any identifier or file-name change (Stage 2 is TODO-0157).

## Assumptions

- `tauri icon` regenerates every file in `src-tauri/icons/` with the same names
  (runbook ENTRY.md; verify with `git status --porcelain src-tauri/icons` after the run: only
  `M` lines, no `??` or `D`).
- The Tauri CLI can write extra PNG sizes to a separate folder; verify with
  `cmd.exe /c bun run tauri icon --help` before Task 3.2 relies on `--png` / `-o`
  (root `CLAUDE.md` Agent Workflow Rule 5). If not, use Edge headless for the 16 and 180 px PNGs.
- Microsoft Edge is installed (Windows 11 default); verify with
  `ls "/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"`.
- Google Fonts' GitHub repo (`github.com/google/fonts`, `ofl/` folder) ships each candidate with
  its `OFL.txt`. Downloads go to their own empty scratchpad folder and are read only as data.

## Open Questions

- Who draws the artwork? — Answered 2026-11-01: the agent drafts SVG concepts; the user picks.
- When does it ship? — Answered 2026-11-01: in a release after the first Fenmark release.

## Milestones

### Milestone 1: Concepts And Selection

- Status: TO BE DONE
- Purpose: Turn the brief into concrete options and get the user's choice before any repo file changes.
- Exit Criteria: The user picked one logo concept and one wordmark font (recorded as DEC entries), and the preview sheet shows both readable at 16, 32, 64, 256 and 1024 px on a light and a dark background.

#### Task 1.1: Create the tracking TODO

- Status: TO BE DONE
- Depends On: none
- Objective: A TODO entry tracks this work and links this plan.
- Steps:
  1. Load the `todo-manager` skill and add an entry (ID assigned by the skill): "Evolve the Fenmark visual identity (Proposal B)", acceptance = this plan's Goal, plan path, "ships after TODO-0155's first release".
- Validation: `grep -n "Fenmark visual identity" docs/todo/TODO.md` prints one line; the skill's validation passes.
- Notes: Never assign the ID by hand (root `CLAUDE.md` Agent Workflow Rule 4).

#### Task 1.2: Draw three logo concepts

- Status: TO BE DONE
- Depends On: none
- Objective: Three 1024×1024 SVG concepts exist in the scratchpad, all on one construction grid.
- Steps:
  1. Define the grid: 1024 canvas, 64-unit module, book body x 160–864 and y 96–928 (keeps the current proportions), one outer corner radius, one stroke width for cover and spine (about 36–40 units, to match today's weight).
  2. Concept A, "ribbon": a gold bookmark ribbon hangs from the top edge on the page side, with a V-notch end that breaks below the cover line.
  3. Concept B, "tab": a small bookmark tab sticks out of the right page edge, near the top.
  4. Concept C, "spine mark": a short gold band cut into the black spine (no extra silhouette).
  5. Each concept uses only `#000000` and `#F5C94D`, `<path>`/`<rect>` only, no transforms that hide coordinates.
- Validation: For each file, `grep -o 'fill="[^"]*"' <file> | sort -u` prints only `fill="#000000"`, `fill="#F5C94D"` (and `fill="none"` on the root); `grep -c "<text" <file>` prints `0` (grep exits 1, which is expected).
- Notes: Files: `<scratchpad>/brand/concept-{a,b,c}.svg`. Respect Hard constraints 2 and 6.

#### Task 1.3: Make three wordmark candidates

- Status: TO BE DONE
- Depends On: none
- Objective: "Fenmark" outlined as SVG paths in three OFL sans fonts.
- Steps:
  1. Download Inter, Manrope and Plus Jakarta Sans (static or variable TTF + `OFL.txt`) from `github.com/google/fonts/tree/main/ofl` into `<scratchpad>/fonts-dl/` (its own empty folder).
  2. Write `<scratchpad>/tools/outline.py` (fonttools `SVGPathPen`) that writes "Fenmark" at weight 600–700 as one `<path>` per glyph, with advance widths from `hmtx` and kerning applied by hand for the pairs `Fe`, `nm`, `ar`, `rk`.
  3. Run it with `uv run --with fonttools python -I <scratchpad>/tools/outline.py <font> <out>` per font.
- Validation: Each output contains no `<text` and no `font` (`grep -c -E "<text|font" <file>` prints `0`); each `OFL.txt` exists next to its font.
- Notes: Keep the script in `<scratchpad>/tools/`, not in the download folder. Sans only (Hard constraint 6).

#### Task 1.4: Build the preview sheet and get the user's pick

- Status: TO BE DONE
- Depends On: 1.2, 1.3
- Objective: The user sees all options at real sizes and picks one concept and one font.
- Steps:
  1. Write `<scratchpad>/brand/preview.html`: each concept at 16, 32, 64, 256 px on `#ffffff`, `#111827` and `#0e0e0e`, inside a `rounded-xl`-like mask (as the app shows it), plus the current logo for comparison; each wordmark beside concept A in a horizontal lockup, on `#0e0e0e` with `#f0ede6` text and on white with `#0e0e0e` text.
  2. Render it to PNG with Edge headless and look at it with the Read tool; fix any concept whose mark detail vanishes at 32 px.
  3. Present the sheet to the user (offer it as an Artifact page) and ask with the native question tool: which concept, which font. This is a Project Gate.
  4. Record the answers as DEC entries with `plan-status.py decision`.
- Validation: Two DEC entries exist (`plan-status.py <plan> show` lists them); the chosen mark detail is visible at 32 px in the rendered PNG.
- Notes: If the user rejects all three, add a new concept task (BLOCKED → re-plan) rather than guessing.

### Milestone 2: Brand Masters

- Status: TO BE DONE
- Purpose: Produce the final source files that every derived asset comes from.
- Exit Criteria: `public/logo-transparent.svg` and the four `docs/brand/` SVGs pass the colour/no-text checks, look correct in the preview sheet, and `docs/brand/README.md` names the font and its licence.

#### Task 2.1: Final logo master

- Status: TO BE DONE
- Depends On: 1.4
- Objective: The chosen concept replaces `public/logo-transparent.svg` with clean geometry.
- Steps:
  1. Refine the chosen concept: snap every coordinate to the grid (integers or .5), equal corner radii, remove redundant nodes.
  2. Keep the root `<svg width="1024" height="1024" viewBox="0 0 1024 1024" fill="none" xmlns="http://www.w3.org/2000/svg">`.
  3. Write it to `public/logo-transparent.svg`.
- Validation: `head -c 120 public/logo-transparent.svg` shows the root above; fill check as in Task 1.2 prints only the two colours; Edge-rendered PNG at 32 and 1024 px matches the picked concept.
- Notes: Hard constraint 2. Do not commit yet; Milestone 3 commits it together with the icons (runbook gotcha).

#### Task 2.2: Wordmark and lockup masters

- Status: TO BE DONE
- Depends On: 1.4, 2.1
- Objective: Four SVG masters and a README exist under `docs/brand/`.
- Steps:
  1. `docs/brand/fenmark-wordmark-dark.svg` (fill `#0e0e0e`) and `fenmark-wordmark-light.svg` (fill `#f0ede6`), tight viewBox.
  2. `docs/brand/fenmark-lockup-dark.svg` and `fenmark-lockup-light.svg`: logo + wordmark, logo height = 1.5 × cap height, gap = 0.5 × logo height; the logo keeps its own two colours in both variants.
  3. `docs/brand/README.md`: what each file is for, the font name, version and OFL licence link, the grid, clear space (= spine width × 2), minimum sizes (icon 16 px, lockup 96 px wide), and "do not" cases (recolour, stretch, add effects, retype the wordmark in a live font).
  4. Commit: `docs(brand): add Fenmark wordmark and lockup masters` (user commits).
- Validation: `grep -c -E "<text|font-family|@font-face" docs/brand/*.svg` prints `0` for every file; the four files render correctly in the preview sheet.
- Notes: OFL allows outlined glyphs in a logo; no font file enters the repo.

### Milestone 3: Integration

- Status: TO BE DONE
- Purpose: Derive every shipped asset from the masters.
- Exit Criteria: App, installers' icon sources, website and OG card all show the new logo; `git status --porcelain src-tauri/icons` shows only modified files; the live dev app shows the new logo on the auth screens and in About.

#### Task 3.1: Regenerate the platform icons

- Status: TO BE DONE
- Depends On: 2.1
- Objective: All of `src-tauri/icons/` comes from the new master.
- Steps:
  1. Confirm Hard constraint 1 (first Fenmark release tag exists: `git tag --list "v*" --sort=-v:refname | head -3` and the CHANGELOG shows the rename released).
  2. Run `cmd.exe /c bun run tauri icon public/logo-transparent.svg` (PowerShell tool or `MSYS_NO_PATHCONV=1`).
  3. Copy the master to `website/assets/logo.svg`.
  4. Commit: `feat(brand): evolve the Fenmark logo and regenerate platform icons` — master, `src-tauri/icons/`, `website/assets/logo.svg` together.
- Validation: `git status --porcelain src-tauri/icons` shows only ` M` lines; `md5sum public/logo-transparent.svg website/assets/logo.svg` prints the same hash twice; Read `src-tauri/icons/32x32.png` and `Square44x44Logo.png` and confirm the mark detail.
- Notes: Hard constraint 4.

#### Task 3.2: Regenerate the website favicons

- Status: TO BE DONE
- Depends On: 3.1
- Objective: `website/favicon.ico`, `favicon-16x16.png`, `favicon-32x32.png`, `favicon-128x128.png`, `apple-touch-icon.png` show the new logo.
- Steps:
  1. Check `cmd.exe /c bun run tauri icon --help` for `--png` and `-o`. If present, run it into `<scratchpad>/favicons` with sizes 16, 32, 128, 180; else render those sizes with Edge headless.
  2. Copy `src-tauri/icons/icon.ico` to `website/favicon.ico` only if its embedded sizes include 16 and 32 (check with `file`); otherwise build the ICO from the PNGs.
  3. apple-touch-icon: 180×180 on an opaque `#0e0e0e` background (iOS fills transparency with black anyway; make it intentional).
  4. Commit: `chore(website): regenerate favicons from the new logo`.
- Validation: `file website/favicon*.png website/apple-touch-icon.png` reports the expected pixel sizes; Read each PNG.
- Notes: Record the tool used in a DEC entry if step 1 falls back.

#### Task 3.3: Make the OG card single-source

- Status: TO BE DONE
- Depends On: 2.2
- Objective: `og-cover.svg` holds the real logo and the outlined wordmark; `og-cover.png` is rasterised from it, and the script can no longer overwrite it with the placeholder.
- Steps:
  1. Edit `website/assets/og-cover.svg`: replace the placeholder logo with the master's paths (scaled group) and the "Fenmark" `<text>` with the light wordmark paths. The tagline lines may stay `<text>` (OG crawlers rasterise the PNG, not the SVG).
  2. Replace the System.Drawing block in `scripts/generate-website-assets.cmd` (lines ~24-38) with an Edge headless call that renders `og-cover.svg` to `og-cover.png` at 1200×630, and move the ffmpeg check so the OG step does not need ffmpeg.
  3. Run only the OG step and check the PNG size stays under ~80 KiB (`docs/todo/TODO_ARCHIVE.md:290` target).
  4. Commit: `chore(website): render the OG card from og-cover.svg`.
- Validation: `file website/assets/og-cover.png` reports 1200 x 630; Read the PNG; `grep -c "FillEllipse" scripts/generate-website-assets.cmd` prints `0`.
- Notes: Script edit is tooling, not app code.

#### Task 3.4: Use the lockup in the website nav

- Status: TO BE DONE
- Depends On: 2.2
- Objective: The nav shows the lockup image in place of logo + plain text, on every page.
- Steps:
  1. Copy `docs/brand/fenmark-lockup-light.svg` to `website/assets/fenmark-lockup.svg`.
  2. Replace the `.nav-brand` inner markup with `<img src="/assets/fenmark-lockup.svg" alt="Fenmark" class="nav-logo" height="28">` in `website/index.html`, `scripts/generate-website-docs.mjs`, `scripts/generate-website-blog.mjs`, and the five hand-written pages; set an explicit `width` from the lockup's aspect ratio to keep CLS at 0 (memory: website CLS).
  3. Rebuild with the PowerShell tool: `bun run website:build-static`.
  4. Commit: `feat(website): use the Fenmark lockup in the nav`.
- Validation: `grep -rn 'alt="Fenmark logo" class="nav-logo"' website scripts --include=*.html --include=*.mjs` prints nothing (exit 1 is expected); open the site locally with `agent-browser` at 1280 and 375 px widths and screenshot the nav.
- Notes: Footer logo (20 px icon) stays as is.

#### Task 3.5: Fix the Vite favicon

- Status: TO BE DONE
- Depends On: 3.1
- Objective: The dev/web favicon is the Fenmark logo, not the SolidJS logo.
- Steps:
  1. Change `index.html:7` to `href="/logo-transparent.svg"`.
  2. Delete `src/assets/logo.svg` if Grep finds no other reference.
  3. Commit: `fix: use the Fenmark logo as the app favicon` (separate commit, root `CLAUDE.md` Rule 6).
- Validation: `grep -rn "src/assets/logo" --include=*.{html,ts,tsx} .` (excluding `node_modules`) prints nothing; `cmd.exe /c bun run build` passes.
- Notes: Discovered during planning (2026-11-01).

#### Task 3.6: Check the live app and store images

- Status: TO BE DONE
- Depends On: 3.1, 3.5
- Objective: The new logo looks right in the real app, and we know if any store image needs a refresh.
- Steps:
  1. Use the `tauri-agent-dev` skill: screenshot the journal picker, password prompt and About overlay in light and dark theme.
  2. Look at `public/promotional/flatpak/*.png` and the README/website screenshots; list any that show the old logo.
  3. If any do, add a follow-up TODO via `todo-manager` (store listings update outside this plan).
- Validation: Screenshots show the new logo, not clipped by `rounded-xl`; the follow-up list is in the task Notes (or "none").
- Notes: Project Gate (manual visual check).

### Milestone 4: Documentation And Tooling

- Status: TO BE DONE
- Purpose: Make the rules durable so future work does not drift.
- Exit Criteria: `docs/DESIGN_SYSTEM.md`, the runbook and the CHANGELOG describe the new state; the `primary` scale is gone and the build passes.

#### Task 4.1: Update the design system

- Status: TO BE DONE
- Depends On: 2.2
- Objective: `docs/DESIGN_SYSTEM.md` documents the Fenmark brand.
- Steps:
  1. Rename the title and intro to Fenmark.
  2. Logo section: meaning of the mark detail, grid, two colours, clear space, minimum size; point to `docs/brand/README.md`.
  3. New "Wordmark and lockups" section: font, outlined-only rule, light/dark variants, where each is used.
  4. Add a "Brand imagery" rule: no marsh/reed/water/medieval imagery (with the reason).
  5. Update the Implementation → Logo paragraph to name the runbook.
- Validation: `grep -c "Mini Diarium" docs/DESIGN_SYSTEM.md` prints `0` (exit 1 expected); `grep -n "docs/brand" docs/DESIGN_SYSTEM.md` prints at least one line.
- Notes: Commit with 4.3: `docs: document the Fenmark brand rules`.

#### Task 4.2: Remove the unused UnoCSS `primary` scale

- Status: TO BE DONE
- Depends On: none
- Objective: `uno.config.ts` no longer defines `colors.primary`; the design system note about it is removed.
- Steps:
  1. Re-run `grep -rln -E "\bprimary-[0-9]" src` (must print nothing) and delete `uno.config.ts:66-77`.
  2. Delete the "Unused color scale" paragraph in `docs/DESIGN_SYSTEM.md`.
  3. Commit: `chore(ui): remove unused primary color scale` (separate commit).
- Validation: `cmd.exe /c bun run build` and `cmd.exe /c bun run test:run` pass; `bg-primary` rules (`uno.config.ts:87`) are untouched.
- Notes: Independent of the logo; may run any time after approval.

#### Task 4.3: Refresh the update-app-icons runbook

- Status: TO BE DONE
- Depends On: 3.1, 3.2, 3.3
- Objective: The runbook lists every touch point found in this plan.
- Steps:
  1. Fix "dark background" → "transparent background".
  2. List all four in-app `<img>` uses, `README.md`, `website/assets/logo.svg` copy, favicons (Task 3.2 method), OG card (Task 3.3 method), `docs/brand/` lockups.
  3. Keep the gotcha (commit SVG and icons together).
- Validation: `grep -c -E "JournalPicker|AboutOverlay|favicon|og-cover|docs/brand" .agents/skills/runbooks/skills/update-app-icons/ENTRY.md` prints `5` or more.
- Notes: Edit the canonical `.agents/skills/` file only, never the `.claude/skills/` mirror (root `CLAUDE.md` Gotcha 3).

#### Task 4.4: CHANGELOG entry

- Status: TO BE DONE
- Depends On: 3.1, 3.4
- Objective: `CHANGELOG.md` `[Unreleased]` describes the refreshed logo, wordmark, OG card and favicon fix.
- Steps:
  1. Add one entry under the right `[Unreleased]` heading, user-facing wording.
- Validation: `grep -n -i "logo" CHANGELOG.md | head -3` shows the new entry under `[Unreleased]`.
- Notes: Follow `docs/best-practices/POST_TASK_BEST_PRACTICES.md`.

### Milestone 5: Cleanup And Final Verification

- Status: TO BE DONE
- Purpose: Ensure the repository contains only intentional final artifacts and the complete change is verified.
- Exit Criteria: Intermediate artifacts are removed, the `## Pre-flight Checks` list passes, all final verification passes, and the plan status is COMPLETED.

#### Task 5.1: Cleanup Intermediate Artifacts

- Status: TO BE DONE
- Depends On: 3.6, 4.1, 4.2, 4.3, 4.4
- Objective: Remove artifacts created only to support implementation.
- Steps:
  1. Confirm no concept SVG, preview HTML, downloaded font or outline script entered the repo (`git status --porcelain` shows only intended paths).
  2. Leave the scratchpad files; they are outside the repo.
  3. Keep `docs/brand/`, regenerated icons and website assets (repository contract).
- Validation: `git status --porcelain | grep -i -E "concept|preview|\.ttf|outline\.py"` prints nothing (exit 1 expected).
- Notes: Do not remove unrelated worktree changes.

#### Task 5.2: Final Verification

- Status: TO BE DONE
- Depends On: 5.1
- Objective: Validate the integrated change after cleanup.
- Steps:
  1. Run every item in `## Pre-flight Checks`.
  2. Run `## Final Verification`.
  3. Close the TODO from Task 1.1 via `todo-manager`.
- Validation: All pre-flight items pass; the TODO is archived.
- Notes: None.

## Project Gates

- **User pick (Task 1.4):** concept and font chosen by the user through the native question tool; no Milestone 2 work before it.
- **Release order (Hard constraint 1):** first Fenmark release tag exists before Task 3.1 is committed.
- **Manual visual check (Task 3.6):** real dev app via `tauri-agent-dev`, light and dark.
- **Commits:** the user commits; the agent only proposes messages (Hard constraint 7).
- **Bookkeeping:** CHANGELOG entry (Task 4.4); TODO via `todo-manager` (Tasks 1.1, 5.2).
- **Formatting:** `cmd.exe /c bun run format` if any `.ts` changed (only `uno.config.ts` is planned).

## Pre-flight Checks

- [ ] `cmd.exe /c bun run type-check`
- [ ] `cmd.exe /c bun run lint`
- [ ] `cmd.exe /c bun run test:run`
- [ ] `cmd.exe /c bun run build`
- [ ] `cargo test --workspace`
- [ ] `bun run website:build-static` (PowerShell tool) leaves no unexpected diff besides `sitemap.xml` `lastmod`
- [ ] `cmd.exe /c bun run pre-commit`

## Decision Log

Write an entry **before moving to the next task**, never retrospectively.
An entry is required when implementation diverges from what this plan specifies (different path,
signature, or approach), when a validation failure forces the plan to adapt, when an unplanned
problem is found, or when a validation is deliberately deferred.
No entry is needed when execution matches the plan.

### DEC-001 — Proposal B chosen; agent draws; ships after the rename

- Date: 2026-11-01
- Task: none (planning)
- Decision: Evolve the current logo (Proposal B), not keep-as-is (A) or full new identity (C). The agent drafts SVG concepts. The update ships in a release after the first Fenmark release.
- Rationale: Visuals are already distinct from Diarium; gold-and-black is the strongest existing asset; a redraw and a wordmark are needed anyway; one change per release keeps users' recognition.

## Final Verification

- Task 5.2 runs the pre-flight list.
- Visual end-to-end: the Windows dev build (`tauri-agent-dev`) shows the new logo on the auth screens and in About; the taskbar/window icon is the new one; the website home, one docs page and one blog page show the lockup in the nav; `og-cover.png` shows the real logo and wordmark.

## Approval Gate

Implementation must not start until the user approves this plan.

## Plan Self-Check

Paste the output of `check-plan.py` here, with the date it was run:

```
$ python .agents/skills/manual-planning/scripts/check-plan.py docs/plans/2026-11-01-fenmark-visual-identity-evolution-plan.md
0 error(s), 0 warning(s)
```

Run: 2026-11-01

## Execution Notes

- Start each session with `plan-status.py <plan> brief`. Before stopping, run `plan-status.py <plan>
  resume` and end with `Stop: <reason> — <detail>`.
- Set status with `plan-status.py set` before starting a task and right after its validation passes.
- Follow `Depends On`, not task numbering.
- Write a `## Decision Log` entry **before starting the next task** whenever execution diverges from
  this plan, an unplanned problem is found, or a validation is deferred — never retrospectively.
- `<scratchpad>` means the session scratchpad directory the harness gives you; artwork drafts never go in the repo until Milestone 2.
