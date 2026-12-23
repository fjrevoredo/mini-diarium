import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { defaultT } from '../i18n';
import { mapTauriError } from './errors';
import { describePluginFailure, describePluginMessage } from './plugin-errors';

/** The code and the message of each `PluginError` in Rust. A detail is `«detail»`. */
function rustMessages(): [string, string][] {
  const source = readFileSync(
    resolve('crates/mini-diarium-core/src/plugin/rhai_loader/validate.rs'),
    'utf-8',
  );
  const start = source.indexOf('impl fmt::Display for PluginError');
  const display = source.slice(start);
  const codes = [...source.slice(0, start).matchAll(/Self::(\w+)(?:\(_\))? => "(\w+)",/g)];
  return codes.map(([, variant, code]) => {
    const arm = new RegExp(`Self::${variant}(?:\\(\\w+\\))? =>[^"]*"((?:[^"\\\\]|\\\\[^])*)"`);
    const literal = arm.exec(display)?.[1] ?? '';
    return [code, literal.replace(/\\\r?\n\s*/g, '').replace(/\{\w+\}/g, '«detail»')];
  });
}

describe('plugin errors', () => {
  const messages = rustMessages();

  it('finds every message in Rust', () => {
    expect(messages).toHaveLength(23);
    expect(messages.every(([, message]) => message.length > 10)).toBe(true);
  });

  it.each(messages)('recognizes the message of %s', (code, message) => {
    const expected = describePluginFailure({ code, detail: '«detail»' }, defaultT);
    expect(expected).not.toBe(defaultT('errors.unexpectedError'));
    expect(mapTauriError(message)).toBe(expected);
  });

  it.each([
    "Expecting ')' at C:\\x/y (line 3, position 7)",
    'Unknown schema: rusqlite, wrong password, os error 5',
    'first line\nsecond / line',
    'costs $& and $1',
  ])('shows the reason of a compile error as it is: %s', (reason) => {
    const expected = `The script has an error: ${reason}`;
    expect(mapTauriError(`The plugin has an error: ${reason}`)).toBe(expected);
    expect(describePluginFailure({ code: 'does_not_compile', detail: reason }, defaultT)).toBe(
      expected,
    );
  });

  it('makes hidden characters of a detail visible', () => {
    const reason = { code: 'unknown_type', detail: 'im\u202eport' };
    expect(describePluginFailure(reason, defaultT)).toContain('im[U+202E]port');
  });

  it('gives a general text for an unknown code', () => {
    expect(describePluginFailure({ code: 'new_code', detail: '/secret' }, defaultT)).toBe(
      defaultT('errors.unexpectedError'),
    );
  });

  it('leaves other messages to mapTauriError', () => {
    expect(describePluginMessage('Import: The plugin has an error: x', defaultT)).toBeNull();
    expect(mapTauriError('The plugins folder could not be opened')).toBe(
      defaultT('errors.plugin.folderNotOpened'),
    );
  });
});
