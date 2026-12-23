/**
 * Characters that change the reading direction, that take no space on the screen, or that are
 * blank but are not a space. Tabs and line ends stay as they are, and also U+FE0E and U+FE0F,
 * which are a normal part of an emoji.
 */
const HIDDEN =
  /(?!\t|\r?\n)[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\u115f\u1160\u3164\uffa0]|\u034f|\u17b4|\u17b5|[\ufe00-\ufe0d]|[\u{e0100}-\u{e01ef}]/gu;

/**
 * Makes hidden characters of a plugin script visible, for example `[U+202E]`. Without this, a
 * script could look different on the screen from the text that runs.
 */
export function visibleText(text: string): string {
  return text.replace(
    HIDDEN,
    (char) => `[U+${char.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}]`,
  );
}
