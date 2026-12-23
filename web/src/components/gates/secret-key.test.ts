import { describe, expect, test } from "bun:test";
import { cursorAfter, formatSecretKey } from "./secret-key";

const PRINTED = "SSP1-ABCD-EFGH-JKMN-PQRS-TVWX-YZ01-2345-6789";

describe("formatSecretKey", () => {
  test("reads a loosely pasted key back into its printed form", () => {
    expect(formatSecretKey(PRINTED.toLowerCase().replaceAll("-", " "))).toBe(PRINTED);
    expect(formatSecretKey(`  ${PRINTED}\n`)).toBe(PRINTED);
    expect(formatSecretKey(PRINTED.slice(5))).toBe(PRINTED);
  });

  test("can be typed and erased one character at a time", () => {
    let typed = "";
    for (const character of PRINTED.replaceAll("-", "")) typed = formatSecretKey(typed + character);
    expect(typed).toBe(PRINTED);

    while (typed) {
      const next = formatSecretKey(typed.slice(0, -1));
      expect(next.length).toBeLessThan(typed.length);
      typed = next;
    }
  });

  test("keeps the cursor beside the character it was at", () => {
    const formatted = formatSecretKey("SSP1-ABXCD-EF");
    expect(formatted).toBe("SSP1-ABXC-DEF");
    expect(cursorAfter(formatted, "SSP1-ABX")).toBe(8);
  });
});
