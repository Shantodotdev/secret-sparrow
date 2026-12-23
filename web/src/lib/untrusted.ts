/**
 * Characters that are invisible or change how the text around them is drawn: control characters,
 * zero-width characters, direction overrides, line separators and unassigned or private ones.
 */
const HIDDEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Co}\p{Cn}\p{Cs}\u115F\u1160\u3164\uFFA0]/gu;

const SHORT_ESCAPES: Record<string, string> = { "\n": "\\n", "\r": "\\r", "\t": "\\t" };

/**
 * Makes text from another program safe to show: every hidden character is written out, so a
 * command cannot look like a different one.
 */
export function visibleText(text: string): string {
  return text.replace(
    HIDDEN,
    (character) => SHORT_ESCAPES[character] ?? `\\u{${character.codePointAt(0)!.toString(16)}}`,
  );
}

/**
 * Writes a command the way it would be typed in a shell. Words with anything but plain
 * characters are quoted, so the borders between words are always clear.
 */
export function visibleCommand(words: string[]): string {
  return words
    .map((word) => {
      if (/^[\w@%+=:,./-]+$/.test(word)) return word;
      return `'${visibleText(word).replaceAll("'", String.raw`'\''`)}'`;
    })
    .join(" ");
}
