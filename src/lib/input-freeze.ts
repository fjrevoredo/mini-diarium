// Shared reference-counted freeze over `document.documentElement.inert`.
// Both native exit (`src/state/exit.ts`) and OS session-lock (`src/state/auth.ts`)
// freeze editor input while flushing so typing cannot slip past snapshot capture,
// and an exit cancellation can never clear an active OS-lock freeze.

let freezeCount = 0;

export function acquireInputFreeze(): () => void {
  freezeCount += 1;
  document.documentElement.inert = true;
  let released = false;
  return () => {
    if (released) return;
    released = true;
    freezeCount = Math.max(0, freezeCount - 1);
    document.documentElement.inert = freezeCount > 0;
  };
}

export function isInputFrozen(): boolean {
  return freezeCount > 0;
}
