const PREFIX = "SSP1";
/** The characters after the prefix: eight groups of four. */
const BODY = 32;

/**
 * Writes a typed or pasted secret key in its printed form, `SSP1-XXXX-...`. Spaces and dashes are
 * ignored, and a key pasted without its prefix gets one. The agent checks the key itself.
 */
export function formatSecretKey(text: string): string {
  const compact = text.toUpperCase().replace(/[^A-Z0-9]/g, "");
  if (PREFIX.startsWith(compact)) return compact;

  const body = compact.startsWith(PREFIX) ? compact.slice(PREFIX.length) : compact;
  const groups = body.slice(0, BODY).match(/.{1,4}/g) ?? [];

  return [PREFIX, ...groups].join("-");
}

/** Where the cursor belongs after formatting, given the text left of it before. */
export function cursorAfter(formatted: string, before: string): number {
  let remaining = formatSecretKey(before).replaceAll("-", "").length;
  let position = 0;
  while (position < formatted.length && remaining > 0) {
    if (formatted[position] !== "-") remaining -= 1;
    position += 1;
  }

  return position;
}
