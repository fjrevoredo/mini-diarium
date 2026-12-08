import { createEffect, createRoot, flush } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { createImmediateValue } from './createImmediateValue';

describe('createImmediateValue', () => {
  it('updates imperative reads immediately and notifies reactive consumers on settlement', () => {
    const observed = vi.fn();
    const state = createRoot((dispose) => {
      const [value, setValue] = createImmediateValue<string>('first');
      createEffect(value, observed);
      return { value, setValue, dispose };
    });
    flush();
    state.setValue('second');
    expect(state.value()).toBe('second');
    flush();
    expect(observed).toHaveBeenLastCalledWith('second', 'first');
    state.dispose();
  });
});
