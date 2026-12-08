import { createEffect, createSignal, type Accessor } from 'solid-js';

/** Load independently of Solid's held async updates, discarding stale responses. */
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
          if (request === generation)
            setState((previous) => ({ ...previous, loading: false, error }));
        },
      );
    return () => {
      generation++;
    };
  });

  return {
    value: () => {
      const current = state();
      if (current.error !== undefined) throw current.error;
      return current.value;
    },
    loading: () => state().loading,
  };
}
