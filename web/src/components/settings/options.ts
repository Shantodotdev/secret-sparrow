import type { Settings } from "../../lib/api";

export type Unit = "seconds" | "minutes" | "hours";

/** Common choices for each time setting, within the ranges the agent accepts. */
export const CHOICES = {
  env_idle_minutes: [15, 30, 60, 120, 240, 480, 720, 1440],
  personal_idle_minutes: [1, 5, 10, 15, 30, 60, 120, 240],
  quick_unlock_hours: [1, 4, 8, 12, 24, 48, 72],
  clipboard_seconds: [10, 20, 30, 60, 120, 300],
  reveal_seconds: [10, 30, 60, 120, 300],
} satisfies Partial<Record<keyof Settings, number[]>>;

export type TimeSetting = keyof typeof CHOICES;

/** "1 minute", "2 hours", "90 minutes". */
export function duration(amount: number, unit: Unit): string {
  if (unit === "minutes" && amount >= 60 && amount % 60 === 0) {
    return duration(amount / 60, "hours");
  }
  const word = unit.slice(0, -1);

  return `${amount} ${amount === 1 ? word : unit}`;
}

/** The choices to offer: the usual ones up to `limit`, always with the current value. */
export function choices(setting: TimeSetting, current: number, limit = Infinity): number[] {
  const offered = CHOICES[setting].filter((value) => value <= limit);
  if (!offered.includes(current)) offered.push(current);

  return offered.sort((a, b) => a - b);
}

/** Applies a change, keeping personal items from staying open longer than the rest. */
export function changedSettings(settings: Settings, change: Partial<Settings>): Settings {
  const next = { ...settings, ...change };
  next.personal_idle_minutes = Math.min(next.personal_idle_minutes, next.env_idle_minutes);

  return next;
}
