import { expect, test } from "bun:test";
import { createGuard, GUARD_MS } from "./guard";

test("nothing is allowed before the content has been shown for a while", () => {
  const guard = createGuard();
  expect(guard.allows("a", 10_000)).toBe(false);

  guard.see("a", 1_000);
  expect(guard.allows("a", 1_000 + GUARD_MS - 1)).toBe(false);
  expect(guard.allows("a", 1_000 + GUARD_MS)).toBe(true);
});

test("a change starts the wait again, and a repeat of the same content does not", () => {
  const guard = createGuard();
  guard.see("a", 0);
  guard.see("a", 500);
  expect(guard.allows("a", GUARD_MS)).toBe(true);

  guard.see("b", 2_000);
  expect(guard.allows("a", 2_001)).toBe(false);
  expect(guard.allows("b", 2_001)).toBe(false);

  guard.see("a", 3_000);
  expect(guard.allows("a", 3_001)).toBe(false);
});

test("content that was hidden has to be shown again", () => {
  const guard = createGuard();
  guard.see("a", 0);
  guard.see(null, 5_000);
  guard.see("a", 6_000);

  expect(guard.allows("a", 6_100)).toBe(false);
});
