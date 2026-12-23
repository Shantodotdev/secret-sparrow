import { expect, test } from "bun:test";
import { visibleCommand, visibleText } from "./untrusted";

test("hidden characters are written out", () => {
  expect(visibleText("a\u202Eb\u200Bc\nd\u001B[2K")).toBe("a\\u{202e}b\\u{200b}c\\nd\\u{1b}[2K");
  expect(visibleText("naïve 日本 ✓")).toBe("naïve 日本 ✓");
});

test("words of a command cannot run into each other", () => {
  expect(visibleCommand(["/bin/bun", "run", "dev"])).toBe("/bin/bun run dev");
  expect(visibleCommand(["/bin/sh", "-c", "echo 'a b'; rm x", ""])).toBe(
    String.raw`/bin/sh -c 'echo '\''a b'\''; rm x' ''`,
  );
  // A letter that only looks like a Latin one is quoted, so it stands out.
  expect(visibleCommand(["b\u0443n"])).toBe("'b\u0443n'");
});
