/** One key press: a key, and whether Ctrl (or Cmd), Shift or Alt are held. */
export type Chord = { key: string; mod: boolean; shift: boolean; alt: boolean };

/** The parts of a keyboard event that matter here. */
export type KeyPress = {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
};

/** How long after the first key of a sequence the second one still counts. */
export const SEQUENCE_MS = 1000;

/**
 * Reads "mod+k", "?" or "g h" (keys pressed one after the other). Throws on an empty or unknown
 * form, so a typo in the code fails at once.
 */
export function parseShortcut(text: string): Chord[] {
  const steps = text.trim().split(/\s+/);

  return steps.map((step) => {
    const parts = step.toLowerCase().split("+");
    const key = parts.pop();
    if (!key || parts.some((part) => !["mod", "shift", "alt"].includes(part))) {
      throw new Error(`Bad shortcut: "${text}"`);
    }

    return {
      key: key === "esc" ? "escape" : key,
      mod: parts.includes("mod"),
      shift: parts.includes("shift"),
      alt: parts.includes("alt"),
    };
  });
}

/** Whether a key press is the chord. Shift is ignored for symbols, which may need it. */
export function matchesChord(chord: Chord, press: KeyPress): boolean {
  if (press.key.toLowerCase() !== chord.key) return false;
  if ((press.ctrlKey || press.metaKey) !== chord.mod || press.altKey !== chord.alt) return false;

  const symbol = chord.key.length === 1 && !/[a-z]/.test(chord.key);
  return symbol || press.shiftKey === chord.shift;
}

/** The keys as the shortcut list shows them: "mod+k" is Ctrl then K. */
export function shortcutKeys(text: string): string[] {
  return parseShortcut(text).flatMap((chord) => [
    ...(chord.mod ? ["Ctrl"] : []),
    ...(chord.alt ? ["Alt"] : []),
    ...(chord.shift ? ["Shift"] : []),
    chord.key === "escape"
      ? "Esc"
      : chord.key.length === 1
        ? chord.key.toUpperCase()
        : chord.key.replace(/^./, (first) => first.toUpperCase()),
  ]);
}

/**
 * Finds the shortcut a key press completes. Keeps the first key of a sequence for a moment, and
 * says "pending" while a second one is expected.
 */
export function createMatcher() {
  let first: { press: KeyPress; at: number } | null = null;

  return function match<Entry extends { chords: Chord[] }>(
    entries: readonly Entry[],
    press: KeyPress,
    now: number,
  ): Entry | "pending" | null {
    const previous = first && now - first.at <= SEQUENCE_MS ? first.press : null;
    first = null;

    if (previous) {
      const sequence = entries.find(
        ({ chords }) =>
          chords.length === 2 &&
          matchesChord(chords[0]!, previous) &&
          matchesChord(chords[1]!, press),
      );
      if (sequence) return sequence;
    }

    const single = entries.find(
      ({ chords }) => chords.length === 1 && matchesChord(chords[0]!, press),
    );
    if (single) return single;

    const starts = entries.some(
      ({ chords }) => chords.length === 2 && matchesChord(chords[0]!, press),
    );
    if (!starts) return null;

    first = { press, at: now };
    return "pending";
  };
}
