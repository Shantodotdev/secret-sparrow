const FOCUSABLE = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled])",
  "textarea:not([disabled])",
  "[tabindex]",
]
  .map((selector) => `${selector}:not([tabindex="-1"])`)
  .join(",");

/** The elements that Tab reaches inside `container`, in order. */
export function focusableIn(container: HTMLElement): HTMLElement[] {
  return [...container.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (element) => element.getClientRects().length > 0,
  );
}

/**
 * The index after a move of `step` in a list of `length` entries, wrapping at both ends.
 * With no current entry (-1), moving down starts at the top and moving up at the bottom.
 */
export function wrapIndex(current: number, step: number, length: number): number {
  if (length === 0) return -1;
  if (current < 0) return step > 0 ? 0 : length - 1;

  return (((current + step) % length) + length) % length;
}

/**
 * The entry that typed text jumps to, or -1. Typing the same letter again moves through the
 * entries that start with it; a longer text may stay on the current entry.
 */
export function typeaheadIndex(labels: string[], typed: string, current: number): number {
  const text = typed.toLowerCase();
  const repeated = [...text].every((character) => character === text[0]);
  const prefix = repeated ? (text[0] ?? "") : text;
  const start = repeated ? current + 1 : Math.max(current, 0);

  for (let offset = 0; offset < labels.length; offset += 1) {
    const index = (start + offset) % labels.length;
    if (labels[index]?.toLowerCase().startsWith(prefix)) return index;
  }

  return -1;
}

/**
 * Arrow up and down, Home and End move focus between the elements marked `data-row` inside the
 * element this handles keys for.
 */
export function moveBetweenRows(event: {
  key: string;
  currentTarget: HTMLElement;
  preventDefault(): void;
}) {
  const rows = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-row]")];
  const current = rows.indexOf(document.activeElement as HTMLElement);
  const next = {
    ArrowDown: wrapIndex(current, 1, rows.length),
    ArrowUp: wrapIndex(current, -1, rows.length),
    Home: 0,
    End: rows.length - 1,
  }[event.key];

  if (next === undefined || !rows[next]) return;
  event.preventDefault();
  rows[next].focus();
}
