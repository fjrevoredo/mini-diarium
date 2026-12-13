---
name: solidjs
description: Use when working on Fenmark's Solid 2 frontend, including components, reactive state, effects, async data, context, browser rendering, or Solid tests.
---

# Solid 2 in Fenmark

Fenmark is a Vite SPA. Use `solid-js` for reactive primitives and context, `@solidjs/web` for browser rendering and DOM components, and `@solidjs/vite-plugin` for compilation. Check the installed type declarations before changing integration options.

- Read [Frontend best practices](../../../docs/best-practices/FRONTEND_BEST_PRACTICES.md) and [the frontend guide](../../../src/CLAUDE.md) for repo conventions and tests.
- Keep computed values in reactive scopes. In `createEffect(compute, effect)`, read every reactive dependency in `compute` and pass the values needed by the side effect. A helper called by the second callback also runs untracked. Return effect cleanup from the second callback.
- Use `onSettled` for one-time work that needs mounted DOM, and return cleanup when the work belongs to the component. See `src/components/layout/MainLayout.tsx` for listener registration that handles late completion.
- Signal writes are staged. Use `flush` only at imperative boundaries that need a committed read, such as atomic editor hydration. Review `src/components/layout/editor-panel/entryHydration.ts` before changing that boundary.
- For app resources with explicit loading and stale-response handling, follow `src/lib/createAsyncValue.ts` and its existing callers.
- In tests, keep same-turn race assertions in the same turn. Use the helper in `src/test/fire-event.ts` when modeling separate user events that settle between actions.

The legacy examples under `references/` describe Solid 1 and are historical. Use the installed Solid 2 types and the repository's current code for API examples. Fenmark does not use Solid Router, SolidStart, or SSR.
