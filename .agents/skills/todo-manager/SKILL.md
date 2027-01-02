---
name: todo-manager
description: |
  End-to-end management of TODO items in `docs/todo/TODO.md`. Covers creation with auto-assigned IDs,
  status tracking, archival of completed items, and format validation. Use when the user asks to add a new TODO,
  check TODO status, archive completed items, or validate the TODO system.
  Triggers: TODO, todo item, add todo, create todo, todo status, archive todo, validate TODO,
  TODO ID, TODO-0001, check TODO, todos, list todos, todo list.
---

# TODO Manager Skill

Manages the full lifecycle of TODO items in `docs/todo/TODO.md` and linked extra detail in `docs/todo/TODO_EXTRA.md`.

## Quick Reference

| Operation | Purpose |
|-----------|---------|
| **Create** | Add a new TODO item with auto-assigned `TODO-XXXX` ID |
| **Track** | Report status: open/closed counts, stale items, ID health |
| **Archive** | Move completed items to `docs/todo/TODO_ARCHIVE.md` |
| **Validate** | Check ID uniqueness, sequential order, format correctness |

## File Layout

```
docs/todo/
  TODO.md          Active backlog (this is the working file)
  TODO_ARCHIVE.md  Completed items (historical, no changes to existing entries)
  TODO_EXTRA.md    Implementation detail of open items, linked via TODO-XXXX-YY
  TODO_EXTRA_ARCHIVE.md  Implementation detail of closed items (same IDs)
```

## Format Rules

- Top-level items: `- [ ] **TODO-XXXX: Title** — description`
- Indented sub-items: `  - [ ] **Title** — description` (free-form, **no ID**)
- Keep a description to about 400 characters: the problem, the acceptance and a link. Put evidence, file paths and notes in a TODO_EXTRA.md section
- IDs are 4-digit zero-padded sequential: `TODO-0001`, `TODO-0002`, ...
- TODO_EXTRA.md items: `## TODO-XXXX-YY: Title` linking back to parent `TODO-XXXX`
- Completed items in TODO.md: `- [x] **TODO-XXXX: Title** — description`
- When archived: `- [x] **TODO-XXXX: Title** (YYYY-MM-DD) — description`
- Case ID: if user feedback led to the item, end the `TODO.md` entry with `Case: MD-CASE-0000`, or `Cases:` and a list. Write only the ID, because the case archive is private and this repository is public
- IDs are **never reused** — scan `TODO.md` and `TODO_ARCHIVE.md` for the highest ID and increment

---

## Operation 1: Create a New TODO

Add a brand-new TODO item to the correct priority section with an auto-assigned ID.

### Step-by-Step

1. **Read** `docs/todo/TODO.md` and `docs/todo/TODO_ARCHIVE.md`.
2. **Scan** for the highest `TODO-XXXX` ID in both files — the new ID is that number + 1, zero-padded to 4 digits.
3. **Format** the new item: `- [ ] **TODO-XXXX: Title** — description` (use em-dash `—` between title and description).
4. **Insert** into the appropriate priority section (High, Medium, Website, or Low), maintaining alphabetical or logical order within the section.
5. **Add the case ID** at the end of the entry if the item comes from user feedback. Use the ID from the task or the archive. Never invent one.
6. **Do NOT** add IDs to new indented sub-items — they stay as `- [ ] **Title** — description`.
7. **Update** the plan milestone or status marker if this TODO references a plan file.

### Example

```
- [ ] **TODO-0020: New feature** — brief description of what must be true
```

### Validation

- `rg -o 'TODO-\d{4}' docs/todo/TODO.md | sort` shows the new ID at the end.
- No duplicate IDs.
- The item is in the correct priority section.

---

## Operation 2: Track TODO Status

Report on the state of the TODO backlog.

### Step-by-Step

1. Read `docs/todo/TODO.md`.
2. Count items by section and status (`[ ]` vs `[x]`).
3. Identify stale items — completed `[x]` items that have been sitting without archival (more than a few days) should be flagged for archival.
4. Check that each parent ID in `TODO_EXTRA.md` is an open item in `TODO.md`, and each parent ID in `TODO_EXTRA_ARCHIVE.md` is in `TODO_ARCHIVE.md`.
5. Report each `TODO-XXXX-YY` section that breaks this rule.

### Validation

- Report format:
  ```
  High: 0 open, 1 completed
  Medium: 7 open, 2 completed
  Website: 1 open
  Low: 8 open
  ---
  Total: 16 open, 3 completed
  Orphaned EXTRA items: (none / list)
  ```

---

## Operation 3: Archive Completed Items

Move completed `[x]` items from `docs/todo/TODO.md` to `docs/todo/TODO_ARCHIVE.md`.

### Step-by-Step

1. Read `docs/todo/TODO.md`.
2. Find all top-level `- [x]` items and their indented sub-items.
3. For each completed top-level item:
   - Insert today's date (ISO format `YYYY-MM-DD`) between the closing `**` and the ` — `: `- [x] **TODO-XXXX: Title** (2026-05-07) — description`.
   - Keep indented sub-items verbatim below their parent.
4. **Prepend** the transformed block to `docs/todo/TODO_ARCHIVE.md` after the `## Completed` heading.
5. **Remove** the completed lines from `docs/todo/TODO.md`. Collapse consecutive blank lines to at most one.
6. **Move** the `TODO-XXXX-YY` sections of the archived items from `TODO_EXTRA.md` to `TODO_EXTRA_ARCHIVE.md`, and update the links to them. Do not change the section IDs, because code comments refer to them.
7. If no completed items exist, note this and stop.

### Compatibility Note

This operation complements the `pre-release` skill which also archives completed items during release preparation. This skill can be used standalone between releases for single-item archival.

### Validation

- Completed items are no longer in `docs/todo/TODO.md`.
- They appear at the top of `docs/todo/TODO_ARCHIVE.md` under `## Completed`.
- Dates are inserted in the correct position (between `**...**` and ` — `).

---

## Operation 4: Validate the TODO System

Run a full consistency check on the TODO files.

### Step-by-Step

1. **ID uniqueness**: each ID has one item heading. The duplicate check below prints nothing.
2. **ID sequence**: gaps are normal, because archived items leave `TODO.md`. No ID may be in both files.
3. **No IDs on sub-items**: Indented `- [` lines must NOT contain `TODO-` pattern.
4. **TODO_EXTRA.md parent validity**: Every `TODO-XXXX-YY` in `TODO_EXTRA.md` has an open parent in `TODO.md`. Every one in `TODO_EXTRA_ARCHIVE.md` has a parent in `TODO_ARCHIVE.md`.
5. **No stale `[x]` without archive date**: Items marked `[x]` in `TODO.md` that haven't been archived are valid but should be flagged.
6. **Format consistency**: All top-level items follow `- [ ] **TODO-XXXX: Title** — description` or `- [x] **TODO-XXXX: Title** — description`.

### Validation Commands

```powershell
# Count TODO items
rg -c '\*\*TODO-\d{4}:' docs/todo/TODO.md

# Print duplicate item IDs (should be empty)
rg --no-filename -o '^- \[.\] \*\*TODO-\d{4}' docs/todo/TODO.md docs/todo/TODO_ARCHIVE.md | ForEach-Object { $_ -replace '.*(TODO-\d{4}).*', '$1' } | Group-Object | Where-Object Count -gt 1

# Check for IDs on sub-items (should be zero)
rg '^  - \[.\] \*\*TODO-' docs/todo/TODO.md

# Check EXTRA parents: open sections in TODO.md, closed sections in TODO_ARCHIVE.md (should be empty)
@{ 'TODO_EXTRA.md' = 'TODO.md'; 'TODO_EXTRA_ARCHIVE.md' = 'TODO_ARCHIVE.md' }.GetEnumerator() | ForEach-Object {
  $items = Get-Content "docs/todo/$($_.Value)" -Raw; $file = $_.Key
  rg -o '^## TODO-\d{4}' "docs/todo/$file" | ForEach-Object { $_ -replace '## ', '' } |
    Where-Object { $items -notmatch "(?m)^- \[.\] \*\*${_}:" } | ForEach-Object { "ORPHAN: $_ in $file" }
}
```

---

## Key Files Reference

| File | Role |
|------|------|
| `docs/todo/TODO.md` | Active backlog — the working TODO file |
| `docs/todo/TODO_ARCHIVE.md` | Completed items archive |
| `docs/todo/TODO_EXTRA.md` | Implementation detail of open TODOs |
| `docs/todo/TODO_EXTRA_ARCHIVE.md` | Implementation detail of closed TODOs |
| `.agents/skills/todo-manager/SKILL.md` | This skill |

## Common Pitfalls

1. **ID reuse** — Never reassign a previously used ID. Always scan for the highest existing `TODO-XXXX` and add 1.
2. **Sub-items getting IDs** — Indented items under a parent TODO are free-form. They must NOT carry `TODO-XXXX` IDs.
3. **Wrong priority section** — Insert new items under the correct `## <Priority>` heading.
4. **Missing em-dash** — Use ` — ` (em-dash with surrounding spaces) between title and description, not ` - ` (hyphen).
5. **Archive date position** — Date goes between `**...**` and ` — `: `**TODO-0001: Title** (2026-05-07) — description`.
6. **Forgetting to remove from TODO.md after archive** — Archiving is a *move*, not a copy.
7. **TODO_EXTRA parent drift** — When a TODO ID changes (should be rare), update all `TODO-XXXX-YY` references in `TODO_EXTRA.md`.
