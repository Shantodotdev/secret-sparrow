import { describe, expect, test } from "bun:test";
import type { Settings } from "../../lib/api";
import { changedSettings, choices, duration } from "./options";

const settings: Settings = {
  env_idle_minutes: 480,
  personal_idle_minutes: 60,
  quick_unlock_hours: 24,
  lock_on_screen_lock: true,
  lock_on_suspend: true,
  clipboard_seconds: 30,
  reveal_seconds: 30,
  backup_folder: null,
};

describe("time settings", () => {
  test("a shorter vault idle time shortens the personal one with it", () => {
    const next = changedSettings(settings, { env_idle_minutes: 15 });
    expect(next.personal_idle_minutes).toBe(15);
    expect(changedSettings(settings, { env_idle_minutes: 120 }).personal_idle_minutes).toBe(60);
  });

  test("offers nothing above the limit, and keeps a value set elsewhere", () => {
    expect(choices("personal_idle_minutes", 10, 15)).toEqual([1, 5, 10, 15]);
    expect(choices("reveal_seconds", 45)).toEqual([10, 30, 45, 60, 120, 300]);
  });

  test("names a time in its largest whole unit", () => {
    expect(duration(90, "minutes")).toBe("90 minutes");
    expect(duration(60, "minutes")).toBe("1 hour");
    expect(duration(30, "seconds")).toBe("30 seconds");
  });
});
