# Frontend Best Practices

Durable rules and diagnostic habits for Mini Diarium's SolidJS frontend. These focus on Solid reactivity, state ownership, Tauri IPC usage, user-facing error handling, TipTap/editor flows, accessibility, and test coverage that catches regressions early.

This is not a full SolidJS or TypeScript style guide. Use TypeScript strict mode, ESLint, Prettier, and the existing component patterns for routine style. This document covers the practices most likely to prevent security, privacy, state, and UI regressions in this codebase.

## Core Rules

### Complexity Warnings Are A Temporary Non-blocking Check

ESLint measures classic McCabe cyclomatic complexity per function, with a maximum of 15. The `complexity` rule runs at `warn`. `bun run lint` has no `--max-warnings 0`, so these warnings do not block CI or the comprehensive local check. This is a temporary exception to [Linting in CI](CI_BEST_PRACTICES.md#linting-in-ci), not permission to ignore lint errors.

Files named `*.test.ts`, `*.test.tsx`, `*.spec.ts`, or `*.spec.tsx` are exempt from **only** the complexity rule. Their other lint rules remain active, and lint errors still block the check. Promotion to `error` needs a separate decision after review of the measured warning backlog.

ESLint complexity and Codecov patch line coverage are independent checks. They are not a per-function TypeScript CRAP score.

### Sort Strings With localeCompare

Never call `Array.sort()` on string arrays without a comparator. The default sort uses Unicode code points and produces incorrect results for non-ASCII characters (font family names, titles, tags). Always pass an explicit comparator:

```typescript
families.sort((a, b) => a.localeCompare(b))
```

### Keep Solid Reactivity Explicit

Solid components execute once. Reactive updates happen through signal reads inside tracked scopes, JSX, memos, effects, resources, and control-flow components.

- Do not destructure props at component scope. Use `props.name` or create accessors when a child helper needs one value.
- Do not treat components like React render functions. A top-level signal read is a snapshot unless it is inside a tracked context.
- Use `createMemo` for derived values used in JSX, especially translated option arrays and filtered lists.
- Use `<Show>`, `<For>`, and `<Switch>/<Match>` for reactive control flow instead of ternaries or `.map()` in JSX.
- Use `onSettled` for one-time startup work that needs mounted DOM. Follow `src/lib/createAsyncValue.ts` for data that reloads with reactive inputs.
- Do not let a failed load throw from a signal, memo, or JSX read. Without an error boundary, Solid 2 stops all later UI updates (`REACTIVITY_HALTED`). Read `error()` from `createAsyncValue`, or catch the error and store it in a signal.
- In `createEffect(compute, effect)`, read every reactive input in `compute`, including values read by helpers such as translators. Pass the derived values to the effect callback.

Diagnostic checks:

```powershell
rg -n "const \{.*\} = props|\\.map\\(.*=>.*<|await " src/components src/state src/lib
```

Review every match manually. Some `.map()` calls are valid outside JSX and some `await` calls are valid inside handlers or lifecycle functions.

### Put State In The Smallest Correct Owner

Use the frontend state modules for cross-component and session-level state. Keep temporary form fields, local loading flags, and draft values inside the component or hook that owns the interaction.

- Global state belongs under `src/state/` only when more than one component needs it or it must reset on session boundaries.
- Session-sensitive state must be reset through `src/state/session.ts` when the journal locks or switches.
- Overlay draft state should reset when the overlay opens if stale values could leak across sessions or actions.
- Preferences stay in `localStorage` unless the settings taxonomy says otherwise.
- Frontend settings are UX preferences, not security enforcement. Rust commands must enforce security and persistence invariants.

Current references:

- `src/state/session.ts`
- `src/state/preferences.ts`
- `docs/decisions/2026-05-settings-storage-taxonomy.md`

### Clamp Changed Preference Limits Once

When the valid range of a numeric preference changes, stored values can be outside the new range. Clamp the value in `loadPreferences()` (`src/state/preferences.ts`, see `autoLockTimeout`) and in the Preferences input. Do not clamp in each consumer, and do not add a migration flag.

### Re-check The Token After Every Await

After every `await`, re-check the token captured before it (session, entry, revision, filter) before writing shared state. An awaited reply can arrive after a lock, a journal switch, a restore, a navigation, a cleared filter, or a newer request. If you write it without a check, it overwrites the newer state, or it brings back state that a reset cleared.

- Capture the token synchronously, before the first `await`: a session mark, a request counter, or a revision counter.
- Compare it on the line before each write after an `await`. This includes the `catch` branch: a stale failure must not set an error or clear a newer filter.
- When a request is stale, return without a write. Do not try to merge a reply that is older than the current state.
- Let every path that changes the same state bump the same counter. A load and a mutation of one list share one revision, and a "clear" bumps the token so that a pending request cannot write its reply.
- An id alone is not a token. Entry ids and tag ids repeat across journals, so an id check does not detect a session reset.
- A component that stays mounted across a prop change (for example an entry id) must check that prop too, and must clear its local busy and error state when the prop changes.
- Test the race with deferred promises. Start the call, change the context, resolve the old promise, then assert that the newer state is unchanged.

Current references:

- `src/state/entryAttachments.ts` (shared load/mutation revision)
- `src/state/tags.ts` (filter token that `clearTagFilter` and the session reset bump; tag-list token that every load bumps)
- `src/components/editor/EntryAttachments.tsx` (`isCurrent`: session mark and entry id re-checked after each backend call)
- `src/components/layout/editor-panel/entryHydration.ts` (request guard before the atomic editor commit)

### Give Reactive Code Outside Components An Owner

Imperative code that creates a memo, an effect or a root (for example a TipTap node view) can run inside an effect callback or `onSettled`. Solid's development build throws there when no owner is set, and an uncaught error stops every later UI update. Capture `getOwner()` in the component body and create the computation in `runWithOwner(owner, ...)`.

- Test such code through the component that mounts it. A test that creates the editor directly does not run in an effect callback and does not find this error.

Current references:

- `src/components/editor/extensions/AttachmentRef.ts` (`owner` option)
- `src/components/editor/DiaryEditor.test.tsx`

### Use Typed Tauri Wrappers

Components and hooks should call typed wrappers from `src/lib/tauri/` or higher-level state helpers, not raw `invoke()` calls.

- Add a wrapper when adding a new backend command.
- Keep wrapper argument names and shapes aligned with the Rust command.
- Keep command-specific formatting and DTO conversion near the wrapper when it is shared.
- Direct Tauri API usage is acceptable for non-command APIs such as dialogs, filesystem reads, window events, or `listen()`.

Diagnostic check:

```powershell
rg -n "invoke\\(" src
```

Most command invocations should be in `src/lib/tauri/` or focused tests.

### Sanitize User-Facing Backend Errors

Raw Tauri errors can expose filesystem paths, SQLite internals, OS details, or crypto internals. Anything rendered in the UI must pass through `mapTauriError()`.

- In components, call `mapTauriError(err, t)` before setting an error signal.
- In state modules without an i18n translator, call `mapTauriError(err)` before setting shared error state or rethrowing for display.
- Add or update tests for new user-visible error paths with deliberately leaky raw strings.
- Treat backend error text matched by `mapTauriError()` as cross-layer API surface.

Required check after changing a user-visible Tauri error path:

```bash
bun run check:ui-errors
```

Diagnostic checks:

```powershell
rg -n "set[A-Za-z]*Error\\((String\\(err\\)|err\\.message|error\\.message|String\\(error\\))" src
rg -n "mapTauriError" src
```

### Keep Sensitive UI Flows Ordered And Testable

The frontend can improve UX for auth and file flows, but it must not become the only enforcement layer.

- Do not show a destructive confirmation until the user has selected the exact target identity or method being changed.
- Do not write key files, export files, or other durable artifacts before the backend operation that authorizes or creates the state has succeeded, unless the workflow explicitly requires a staged temp file.
- When a flow has backend registration plus filesystem work, tests should assert call ordering and cleanup behavior.
- UI guards such as disabled buttons are convenience only. Backend tests must cover the invariant.

Good tests for these flows assert what matters externally: which backend wrapper was called, which file operation happened, what error was shown, and whether the UI allowed the next step.

### Treat TipTap Content As Encrypted HTML

The entry `text` field is HTML generated by TipTap. It is encrypted by the backend as part of the entry row.

- Do not convert entry content to Markdown in frontend save paths.
- Sanitize or constrain new editor extensions before they can emit arbitrary attributes or scriptable content.
- Put standalone editor extensions under `src/components/editor/extensions/`.
- Preserve the alignable block wrapper model when adding block nodes that need text alignment.
- Avoid editor lifecycle effects that can loop between content load, save, and empty-state computation.
- Before configuring a TipTap extension, read its installed source at `node_modules/@tiptap/<extension>/dist/index.js` to verify actual defaults and `configure()` merge behavior. The call does a **deep merge** — setting one attribute to `null` does not clear defaults set elsewhere in the extension.

Current references:

- `src/components/editor/DiaryEditor.tsx`
- `src/components/layout/EditorPanel.tsx`
- `src/components/layout/editor-panel/`

### Overlay Focus — Use The Guarded Components

Kobalte moves focus two animation frames after an overlay opens or closes, and it does not check where focus is at that time. On a busy machine those frames can come more than a second late, and the rest of the user's typing then goes to another element.

- Import `Dialog` from `src/components/ui/Dialog.tsx`, never from `@kobalte/core/dialog` (lint enforces this).
- Give each `DropdownMenu.Content` `ref={keepFocusOutside}` from `src/lib/focus-guard.ts`.

### Automatic Focus — Never After The First User Input

An animation frame can come more than a second late on a busy machine. Code that moves focus without a user action must stop at the first key or pointer press, and must move the DOM focus in the same frame as its check.

- Do not use TipTap's `commands.focus()` for automatic focus: it moves the DOM focus one frame later, after your check. Use `focusEditorEnd` from `src/components/layout/editor-panel/initialEditorFocus.ts`.

### Controlled Dialog Lifecycle — Reset On Open

All overlay dialogs in this project use Kobalte's **controlled** `Dialog` (`<Dialog open={props.isOpen}>`). Kobalte's controlled Dialog does **not** fire `onOpenChange` when the parent externally sets `open={false}`. This means cleanup on close is unreliable — avoid it.

**The correct pattern:**

```tsx
// 1. Reset transient state when the overlay becomes visible.
//    This is the single authoritative reset path.
createEffect(() => {
  if (props.isOpen) {
    setError(null);
    setResult(null);
    // reset any other transient form/filter state
  }
});

// 2. Single close handler — the only code path that calls props.onClose().
//    Centralises the exporting-guard and prevents duplicate calls.
const handleClose = () => {
  if (exporting()) return;
  props.onClose();
};

// 3. Wire all close triggers through handleClose.
const handleOpenChange = (open: boolean) => { if (!open) handleClose(); };
const handleKeyDown   = (e: KeyboardEvent) => { if (e.key === 'Escape') handleClose(); };
// JSX: <button onClick={handleClose}>Cancel</button>
// JSX: <Dialog.CloseButton ...> (fires onOpenChange, already handled above)
```

**Why reset on open, not on close:**

- "On close" is unreliable in controlled dialogs because `onOpenChange` is only fired for user-initiated closes (X button, Escape via Kobalte internals), not when the parent sets `open={false}`.
- "On open" fires every time the dialog becomes visible, regardless of how it was previously hidden.
- A single `createEffect` that depends on `props.isOpen` re-runs whenever the prop goes `false → true`.

**Testing the lifecycle:**

To assert that state is cleared on reopen, render a `ToggleWrapper` that controls `isOpen` via a `createSignal`, trigger the state change (error or success), then close and reopen:

```tsx
it('clears result when reopened', async () => {
  function ToggleWrapper() {
    const [open, setOpen] = createSignal(true);
    return (
      <>
        <button data-testid="close" onClick={() => setOpen(false)}>close</button>
        <button data-testid="open"  onClick={() => setOpen(true)}>open</button>
        <MyOverlay isOpen={open()} onClose={() => setOpen(false)} />
      </>
    );
  }
  // ... trigger the state ...
  fireEvent.click(screen.getByTestId('close'));
  fireEvent.click(screen.getByTestId('open'));
  // Use a positive assertion that can only pass when state was cleared:
  await waitFor(() => expect(screen.getByRole('button', { name: /^Submit$/ })).toBeInTheDocument());
});
```

Prefer **positive assertions** (an element that ONLY appears when state is clean) over negative assertions (`not.toBeInDocument`) when testing state-after-reopen, because negative assertions can pass spuriously when the portal content is temporarily hidden by Kobalte rather than removed.

Reference implementation: `src/components/overlays/ExportOverlay.tsx`.

### Keep Component Boundaries Boring

Large components should be split by responsibility, not by arbitrary line count.

- Shell components own layout, dialog state, and orchestration.
- Child form components own their fields, validation messages, and submit handlers.
- Reusable hooks own lifecycle and side effects that need focused tests.
- Pure helpers should live in `src/lib/` or a nearby module when they are component-specific.

Useful signs that a split is justified:

- one component mixes unrelated forms or tabs
- a lifecycle effect is hard to test through the UI
- tests need excessive setup to exercise a small behavior
- a helper is duplicated in multiple components

### Treat Large Frontend Files As Design Smells

Line count is a review signal, not an automatic refactor mandate. A large file is acceptable only when it has one clear responsibility and splitting it would make the workflow harder to understand or test.

Soft limits trigger a split review:

- UI components and overlay shells: 250 lines
- complex editor, layout, or workflow components: 350 lines
- hooks and state modules: 220 lines
- frontend utility modules: 250 lines
- focused test files: 450 lines

Hard limits require an explicit justification in the PR or a split plan:

- UI components and overlay shells: 400 lines
- complex editor, layout, or workflow components: 550 lines
- hooks and state modules: 350 lines
- frontend utility modules: 400 lines
- focused test files: 750 lines

Prefer splits that preserve the user's workflow:

- shell component vs. tab/form components
- component rendering vs. lifecycle hook
- lifecycle hook vs. pure helper
- Tauri wrapper/state orchestration vs. UI presentation
- test fixture setup vs. behavior assertions

Do not split just to satisfy a number if the result creates indirection without clearer ownership. Do require a written reason when a file stays above a hard limit.

Diagnostic check:

```powershell
Get-ChildItem src -Recurse -Include *.ts,*.tsx |
  Where-Object { $_.FullName -notmatch '\\node_modules\\|\\.generated\\.' } |
  ForEach-Object {
    $lines = (Get-Content $_.FullName).Count
    if ($lines -ge 250) { "{0,5} {1}" -f $lines, $_.FullName }
  } |
  Sort-Object -Descending
```

## Preferences Panel UI Patterns

Every settings panel is a `<div class="space-y-6 focus:outline-none">` tab panel. The rules below define the exact class strings for each recurring element type. Use them verbatim — do not substitute raw hex colours, Tailwind palette shades, or `dark:` variants for theme tokens (`text-primary`, `text-secondary`, `text-tertiary`, `text-error`, `border-primary`, `bg-primary`, `bg-secondary`, `bg-tertiary`, `bg-hover`, `interactive-primary`, `interactive-destructive`).

### Registering a new semantic theme token

These tokens (`bg-primary/secondary/tertiary/hover/active`, `text-primary/secondary/tertiary/muted`, `border-primary/secondary`, and the `bg/border/text-{success,error,warning,info}` status colors) are backed by CSS custom properties defined once in `src/index.css`'s `:root`/`.dark` blocks. They must also be registered as static entries in `uno.config.ts`'s `rules` array (e.g. `['bg-hover', { 'background-color': 'var(--bg-hover)' }]`) — **not** left as a bare class in `src/index.css` and **not** added to `theme.colors`. `theme.colors` shares one value across `bg-`/`text-`/`border-` for a given key, but here `--bg-primary`/`--text-primary`/`--border-primary` are three different vars with different values under the same semantic name, which `theme.colors` can't represent. A token only present as a plain CSS class compiles fine on its own but silently produces **no CSS at all** when combined with any UnoCSS variant (`hover:`, `focus:`, `disabled:`, `data-[...]:`, `group-hover:`) — no build error, just a missing rule (see TODO_ARCHIVE.md's `TODO-0066` for the incident this caused).

### Section heading (named group, no `for` target)

Used when a tab section contains multiple related controls rather than a single labeled input.

```tsx
<h3 class="text-sm font-medium text-primary mb-3">{t('...')}</h3>
```

Followed immediately by a description paragraph when one exists:

```tsx
<p class="text-xs text-tertiary leading-relaxed mb-3">{t('...')}</p>
```

### Field label (directly above a single control)

Used directly above a `<select>`, `<input>`, or read-only value block. Always a `<label>` with a matching `for` / `id` pair.

```tsx
<label for="input-id" class="block text-sm font-medium text-secondary mb-2">
  {t('...')}
</label>
```

Hint text that follows the control (below it) uses `mt-2`:

```tsx
<p class="mt-2 text-xs text-tertiary leading-relaxed">{t('...')}</p>
```

### Field label with inline actions (header + buttons row)

When a section header sits on the same line as "Select all / Select none" or similar links:

```tsx
<div class="flex items-center justify-between mb-1">
  <label class="block text-sm font-medium text-secondary">{t('...')}</label>
  <div class="flex gap-3">
    <button type="button" class="text-xs text-blue-500 hover:underline">{t('...')}</button>
  </div>
</div>
<p class="text-xs text-tertiary leading-relaxed mb-3">{t('...')}</p>
```

### Select control

```tsx
<select
  id="input-id"
  class="w-full px-3 py-2 border border-primary bg-primary text-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
>
```

### Text input (full-width)

```tsx
<input
  type="text"
  id="input-id"
  class="w-full px-3 py-2 border border-primary bg-primary text-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
/>
```

Compact inline variant (e.g. short number field inside a row):

```tsx
<input
  type="number"
  class="w-20 px-2 py-1 text-sm border border-primary rounded-md bg-primary text-primary focus:outline-none focus:ring-2 focus:ring-blue-500"
/>
```

### Checkbox row

Wrap both the input and its text label in one `<label>` so the entire row is a click target.

```tsx
<label class="flex items-center gap-3">
  <input
    type="checkbox"
    class="h-4 w-4 rounded border-primary text-blue-600 focus:ring-blue-500"
  />
  <span class="text-sm text-secondary">{t('...')}</span>
</label>
```

### Read-only value display

```tsx
<div class="px-3 py-3 bg-tertiary border border-primary rounded-md text-sm text-secondary font-mono break-all">
  {value}
</div>
```

### Primary action button

```tsx
<button
  type="button"
  class="px-4 py-2 text-sm font-medium interactive-primary rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:ring-offset-2 disabled:opacity-50 disabled:cursor-not-allowed"
>
```

### Destructive action button

```tsx
<button
  type="button"
  class="px-4 py-2 text-sm font-medium interactive-destructive rounded-md focus:outline-none focus:ring-2 focus:ring-red-500 focus:ring-offset-2"
>
```

### Error message

Always use the `text-error` theme token and `role="alert"`.

```tsx
<p class="text-xs text-error" role="alert">{errorMessage()}</p>
```

### Section divider

```tsx
<div class="border-t border-primary pt-4 mt-4">
```

### Diagnostic check

```powershell
rg -n "text-red-[0-9]|text-green-[0-9]" src/components/overlays/preferences
```

Raw Tailwind palette colours in preferences panels are almost always a mistake — they should be theme tokens.

## Testing Rules

### Use The Project Test Harness

Component tests use Vitest and `@solidjs/testing-library`.

- Use `renderWithI18n(() => <Component />)`, not bare `render()`, for components that render translated text.
- Keep Tauri command mocks at the wrapper or state boundary.
- Use `waitFor` for UI that changes after promises, effects, or resources. After an awaited state change, prefer `await waitFor(() => expect(screen.getByText(text)).toBeInTheDocument())` to `screen.findByText(text)`, which can miss an element that is present. Let the on-mount load settle before you interact.
- Assert real behavior. A test that only runs lines raises coverage but protects nothing. If you find a weak test next to your change, fix it.
- Do not assert private signal names when a visible behavior or wrapper call can be asserted.

Reference:

- `src/test/i18n-test-utils.tsx`
- `src/test/setup.ts`

### Keep Vitest Files Isolated

The [Vitest configuration](../../vitest.config.ts) reuses workers through `vmForks` and gives each file a separate VM. Keep ordinary tests in the default project. If a test depends on a host API that behaves differently in a VM, reproduce the incompatibility and document it beside `forkTests`. Add the exact file path there and verify [runner ownership](CI_BEST_PRACTICES.md#test-runner-ownership). Keep isolation enabled and restore mocks, globals, and timers after each test.

Use fake timers when elapsed time drives behavior. Advance the clock through the event being tested, then await the resulting UI change. For promise-driven updates, use `waitFor`. A wrapper that changes the polling interval should forward the caller's options after its defaults so an explicit interval, timeout, or container still takes effect.

### Add Characterization Tests Before Risky Refactors

Before splitting a component, changing an editor lifecycle hook, or moving auth form logic, add tests that describe the current user-visible behavior.

Good characterization tests cover:

- happy path and failure path
- reset behavior when overlays reopen or sessions lock
- ordering of backend and filesystem calls for sensitive flows
- E2E selectors that must remain stable

After the refactor, keep or adapt those tests so the behavior remains pinned.

### Preserve E2E Reachability

The default E2E viewport is below the `lg` breakpoint. Sidebar and overlay visibility changes can make existing flows unreachable.

- Do not remove or rename documented `data-testid` attributes without updating `e2e/AGENTS.md`, `src/AGENTS.md`, and affected specs.
- If a visibility default changes, audit `e2e/specs/` at the 800x660 clean-mode viewport.
- Prefer accessible names and roles first; use `data-testid` for stable app-specific controls that are hard to select semantically.

Diagnostic check:

```powershell
rg -n "data-testid|isSidebarCollapsed|is[A-Za-z]+Open" src e2e
```

## UI And Accessibility Rules

- Every input needs a visible label or an accessible label.
- Error banners and validation messages that need announcement should use `role="alert"` or an equivalent existing pattern.
- Icon-only buttons need an accessible name.
- Every `onMouseOver` that updates visible UI state must be accompanied by `onFocus`; every `onMouseLeave` by `onBlur`. Extract the shared logic to a helper that accepts `EventTarget | null`, then pass `e.target` from each inline lambda so each handler retains its precise SolidJS event type.
- Dialogs and overlays must have a clear close path and must not leave stale draft state in a later session.
- Keep layout behavior stable at the E2E viewport and common desktop widths before refining visual polish.

### Use Design-System Tokens, Not Invented Ad Hoc Styles

Every recurring visual pattern (primary/destructive buttons, status text, surfaces, borders) already has a predefined class in `docs/DESIGN_SYSTEM.md` / `src/index.css` — `.interactive-primary`, `.interactive-destructive`, `.text-destructive`, `.text-interactive`, `.btn-active`, the `bg-*`/`text-*`/`border-*` theme tokens, and the status `bg/border/text-{success,error,warning,info}` set. Before writing a `class` string:

- Check `DESIGN_SYSTEM.md`'s utility list and this file's "Preferences Panel UI Patterns" section for an existing match, and reuse it verbatim.
- Never substitute a raw hex color, a raw Tailwind palette shade (`bg-red-600`, `text-blue-500`), or a one-off combination (custom opacity, `hover:underline`, a new weight) that happens to look similar to a token that already exists.
- Similar-looking tokens are not interchangeable: `.interactive-destructive` (filled button) and `.text-destructive` (text-only link) both signal "destructive," but swapping one for the other changes the control's visual weight and must be a deliberate design call, not a drive-by substitution — this exact mix-up downgraded the Reset Journal button from a filled destructive button to a link and had to be reverted.
- If no existing token fits, that is a design-system gap, not license to style the one component by hand: add the token to `src/index.css` (see "Registering a new semantic theme token" above) and document it in `DESIGN_SYSTEM.md` in the same change.

### Keep Controls Clear Of The Overlay Scrollbar

The overlay scrollbar of WebKitGTK (Linux) takes no layout space, but it takes all clicks in the last 21 px of an area that scrolls. The width can change with the GTK theme. A control in that strip looks normal and does not react.

- Leave at least 24 px between a control and the right edge of its scroll area. `pr-2` is not sufficient. In an area that scrolls horizontally, the bottom edge needs this space.
- In a dialog with padding, move the scrollbar into that padding: `-mx-8 px-8` in a `p-8` dialog keeps the content aligned with the title. The left side also needs the space, because the scroll area cuts off focus rings at its edge. If a control touches the top or bottom edge, add `-my-1 py-1`. `PanelOverlay.tsx` is an example.
- jsdom has no scrollbars, and a script click or a WebDriver element click does not prove that the pointer reaches the control. Check with a real pointer (`xdotool`) on Linux.

### Use The Standard Overlay Surface Pattern

Dialog and overlay surfaces should follow the existing tokenized pattern used by `ImportOverlay`, `ExportOverlay`, `PreferencesOverlay`, `LinkOverlay`, and other working dialogs:

- Backdrop: `style={{ 'background-color': 'var(--overlay-bg)' }}`
- Dialog surface: `bg-primary`
- Dialog elevation: `style={{ 'box-shadow': 'var(--shadow-lg)' }}`

Do not introduce ad hoc surface tokens such as `bg-surface` unless the token is already defined in `src/index.css`. Overlay/dialog regressions can look fine in JSX review but render transparent at runtime if a non-existent class token is used.

When touching dialog styling:

- compare the changed dialog with an existing working overlay before changing broader theme code
- add or update a focused regression test if the surface token, backdrop token, or elevation token changes

## Diagnostics

Use these checks when reviewing frontend work:

```bash
bun run type-check
bun run lint
bun run test:run
bun run check:ui-errors
bun run format:check
```

Run additional checks when relevant:

```bash
bun run validate:locales
bun run test:e2e
```

Suggested investigation commands:

```powershell
rg -n "const \{.*\} = props" src
rg -n "invoke\\(" src
rg -n "mapTauriError|set[A-Za-z]*Error" src
rg -n "createEffect|onSettled|createAsyncValue|createMemo" src/components src/state
rg -n "data-testid" src e2e
```

## Review Checklist

Use this checklist for frontend PRs:

- Reactivity: no prop destructuring, no accidental top-level signal snapshots, derived values are memos when needed.
- State: session-sensitive state resets on lock/switch, local form state stays local, preferences follow the settings taxonomy, and every write after an `await` re-checks the token captured before it.
- IPC: components use typed wrappers, user-facing backend errors are sanitized, command shape changes are tested.
- Security UX: sensitive flows have explicit target selection, correct operation ordering, and backend invariant coverage.
- Editor: TipTap content remains HTML, editor effects do not create load/save loops, extension behavior is constrained and tested.
- Testing: characterization tests cover risky refactors, async UI uses `waitFor`, E2E selectors and viewport reachability are preserved.
- Accessibility: inputs, dialogs, icon buttons, and errors expose stable accessible names or roles.
- Styling: new `class` strings reuse existing `DESIGN_SYSTEM.md` tokens (no raw hex, raw Tailwind palette shades, or invented one-offs for a pattern that already has a predefined class).
- File size: files above soft limits have a clear responsibility boundary; files above hard limits have an explicit justification or split plan.
