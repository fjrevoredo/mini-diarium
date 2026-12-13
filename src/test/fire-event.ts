import { fireEvent as dispatch } from '@solidjs/testing-library';
import { flush } from 'solid-js';

/** Deliver one user event and settle its updates before the next simulated event. */
export const fireEvent: typeof dispatch = new Proxy(dispatch, {
  apply(target, thisArg, args) {
    const result = Reflect.apply(target, thisArg, args);
    flush();
    return result;
  },
  get(target, property, receiver) {
    const value: unknown = Reflect.get(target, property, receiver);
    if (typeof value !== 'function') return value;
    return (...args: unknown[]) => {
      const result: unknown = Reflect.apply(value, target, args);
      flush();
      return result;
    };
  },
});
