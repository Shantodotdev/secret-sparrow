const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/**
 * How long ago or how far ahead `at` is, in a few characters: "just now", "5 min ago", "in 3 h".
 * Anything a month or more away is a date.
 */
export function relativeTime(at: number, now: number): string {
  const distance = Math.abs(now - at);
  if (distance < 45_000) return "just now";

  const [amount, unit] =
    distance < HOUR
      ? [Math.max(1, Math.round(distance / MINUTE)), "min"]
      : distance < DAY
        ? [Math.round(distance / HOUR), "h"]
        : [Math.round(distance / DAY), "d"];

  if (unit === "d" && amount >= 30) return dateOnly(at);

  return at <= now ? `${amount} ${unit} ago` : `in ${amount} ${unit}`;
}

/** A date such as "3 Mar 2026". */
export function dateOnly(at: number): string {
  return new Intl.DateTimeFormat("en-GB", { dateStyle: "medium" }).format(at);
}

/** Date and time, for tooltips. */
export function dateTime(at: number): string {
  return new Intl.DateTimeFormat("en-GB", { dateStyle: "medium", timeStyle: "short" }).format(at);
}

/** "1 key", "3 keys". */
export function count(amount: number, one: string, many = `${one}s`): string {
  return `${amount} ${amount === 1 ? one : many}`;
}
