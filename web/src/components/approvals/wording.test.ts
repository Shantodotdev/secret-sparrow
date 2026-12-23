import { expect, test } from "bun:test";
import { coverText, scopeText, shortCommand, timeLeft } from "./wording";

test("a prefix rule says that further arguments are covered, an exact one does not", () => {
  const words = ["/home/demo/.bun/bin/bun", "run", "dev"];
  expect(coverText({ starts_with: words }, "/home/demo/code/lantern-shop/.git")).toBe(
    "Allowing for 8 hours or always covers bun run dev, with any further arguments, in lantern-shop.",
  );
  expect(scopeText({ exactly: words })).toBe("only this exact command");
});

test("hidden characters in a command or folder cannot change the sentence", () => {
  const text = coverText({ starts_with: ["/bin/run\u202E", "a b"] }, "/code/x\u200By");
  expect(text).not.toContain("\u202E");
  expect(text).not.toContain("\u200B");
  expect(shortCommand(["/bin/sh", "-c", "a; b"])).toBe("sh -c 'a; b'");
});

test("the countdown never goes below zero", () => {
  expect(timeLeft(65_000, 0)).toBe("1:05");
  expect(timeLeft(0, 65_000)).toBe("0:00");
});
