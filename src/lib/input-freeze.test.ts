import { describe, expect, it } from 'vitest';
import { acquireInputFreeze, isInputFrozen } from './input-freeze';

describe('lib/input-freeze', () => {
  it('holds document.documentElement.inert until every overlapping freeze releases', () => {
    expect(isInputFrozen()).toBe(false);
    expect(Boolean(document.documentElement.inert)).toBe(false);

    const releaseFirst = acquireInputFreeze();
    expect(isInputFrozen()).toBe(true);
    expect(document.documentElement.inert).toBe(true);

    const releaseSecond = acquireInputFreeze();
    expect(isInputFrozen()).toBe(true);
    expect(document.documentElement.inert).toBe(true);

    // Releasing the first handle (e.g. exit-cancelled) must not clear the second (e.g. OS lock).
    releaseFirst();
    expect(isInputFrozen()).toBe(true);
    expect(document.documentElement.inert).toBe(true);

    // Double-release of the first handle must be idempotent and never underflow.
    releaseFirst();
    expect(isInputFrozen()).toBe(true);
    expect(document.documentElement.inert).toBe(true);

    releaseSecond();
    expect(isInputFrozen()).toBe(false);
    expect(Boolean(document.documentElement.inert)).toBe(false);
  });
});
