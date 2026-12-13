import { createSignal } from 'solid-js';

/** Reactive state that is also read synchronously by imperative event guards. */
export function createImmediateValue<
  T extends string | number | boolean | null | readonly unknown[],
>(initial: T): [() => T, (value: T) => void] {
  let current = initial;
  // Solid's value overload uses Exclude<T, Function>; T is restricted to non-functions above.
  // eslint-disable-next-line @typescript-eslint/no-unsafe-function-type
  const [signal, setSignal] = createSignal<T>(initial as Exclude<T, Function>);
  return [
    () => {
      signal();
      return current;
    },
    (value) => {
      current = value;
      setSignal(() => value);
    },
  ];
}

export const createImmediateBoolean = createImmediateValue<boolean>;
