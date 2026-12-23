import { describe, expect, test } from "bun:test";
import { typeaheadIndex, wrapIndex } from "./focus";

test("wrapIndex wraps both ways and enters an unfocused list from the right end", () => {
  expect([wrapIndex(2, 1, 3), wrapIndex(0, -1, 3)]).toEqual([0, 2]);
  expect([wrapIndex(-1, 1, 3), wrapIndex(-1, -1, 3)]).toEqual([0, 2]);
  expect(wrapIndex(0, 1, 0)).toBe(-1);
});

describe("typeaheadIndex", () => {
  const stages = ["dev", "demo", "prod", "preview"];

  test("cycles through entries when one letter is repeated", () => {
    expect(typeaheadIndex(stages, "p", 0)).toBe(2);
    expect(typeaheadIndex(stages, "pp", 2)).toBe(3);
    expect(typeaheadIndex(stages, "ppp", 3)).toBe(2);
  });

  test("narrows from the current entry as more is typed", () => {
    expect(typeaheadIndex(stages, "pre", 2)).toBe(3);
    expect(typeaheadIndex(stages, "de", 0)).toBe(0);
    expect(typeaheadIndex(stages, "x", 0)).toBe(-1);
  });
});
