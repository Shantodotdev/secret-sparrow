import { describe, expect, test } from "bun:test";
import { count, relativeTime } from "./format";

const now = Date.UTC(2026, 11, 23, 12);
const minutes = (amount: number) => amount * 60_000;

describe("relativeTime", () => {
  test("keeps past and future apart", () => {
    expect(relativeTime(now - minutes(5), now)).toBe("5 min ago");
    expect(relativeTime(now + minutes(5), now)).toBe("in 5 min");
  });

  test("changes unit at the hour and the day, and ends in a date", () => {
    expect(relativeTime(now - 10_000, now)).toBe("just now");
    expect(relativeTime(now - minutes(59), now)).toBe("59 min ago");
    expect(relativeTime(now - minutes(60), now)).toBe("1 h ago");
    expect(relativeTime(now - minutes(24 * 60), now)).toBe("1 d ago");
    expect(relativeTime(now - minutes(40 * 24 * 60), now)).toBe("13 Nov 2026");
  });
});

test("count picks the singular only for one", () => {
  expect([count(0, "key"), count(1, "key"), count(2, "key")]).toEqual([
    "0 keys",
    "1 key",
    "2 keys",
  ]);
});
