import { createEffect, createSignal, type Accessor } from 'solid-js';
import { createLogger } from './logger';

const log = createLogger('AsyncValue');

/**
 * Load independently of Solid's held async updates, discarding stale responses.
 *
 * `value()` never throws. Without an error boundary, an error thrown into Solid's
 * scheduler stops every later UI update. After a failed load, `value()` keeps the last
 * good result and `error()` holds the reason.
 */
export function createAsyncValue<K, T>(source: Accessor<K>, load: (key: K) => Promise<T>) {
  const [state, setState] = createSignal<{
    value: T | undefined;
    loading: boolean;
    error: unknown;
  }>({ value: undefined, loading: true, error: undefined });
  let generation = 0;

  createEffect(source, (key) => {
    const request = ++generation;
    setState((previous) => ({ ...previous, loading: true, error: undefined }));
    void Promise.resolve()
      .then(() => load(key))
      .then(
        (value) => {
          if (request === generation) setState({ value, loading: false, error: undefined });
        },
        (error: unknown) => {
          if (request !== generation) return;
          log.error('Load failed:', error);
          setState((previous) => ({ ...previous, loading: false, error }));
        },
      );
    return () => {
      generation++;
    };
  });

  return {
    value: () => state().value,
    loading: () => state().loading,
    error: () => state().error,
  };
}
