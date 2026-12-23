import { describe, expect, it } from 'vitest';
import { defaultT } from '../i18n';
import { mapTauriError } from './errors';
import { visibleText } from './untrusted-text';

describe('visibleText', () => {
  it.each([
    ['\u202e', '[U+202E]'],
    ['\u200b', '[U+200B]'],
    ['\u0007', '[U+0007]'],
    ['\u0085', '[U+0085]'],
    ['\u2028', '[U+2028]'],
    ['\u3164', '[U+3164]'],
    ['\u034f', '[U+034F]'],
    ['\ufe01', '[U+FE01]'],
    ['\u{e0041}', '[U+E0041]'],
    ['\u{e0100}', '[U+E0100]'],
    ['\r', '[U+000D]'],
  ])('shows a hidden character as a code: %j', (hidden, code) => {
    expect(visibleText(`a${hidden}b`)).toBe(`a${code}b`);
  });

  it('keeps normal text, tabs, line ends and emoji', () => {
    const text = 'let x = "é 日本語 हिन्दी";\r\n\tx\n❤\ufe0f 😀';
    expect(visibleText(text)).toBe(text);
  });

  it.each(['Script failed', 'File is too large'])(
    'is used for the error of a script (%s)',
    (text) => {
      expect(mapTauriError(`${text}: \u202eabc`, defaultT)).toBe(`${text}: [U+202E]abc`);
    },
  );
});
