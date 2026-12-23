import { expect, test } from "bun:test";
import { DEFAULT_OPTIONS, parseOptions } from "./options";

test("broken storage falls back to the defaults", () => {
  for (const text of [null, "", "{", "[]", '"words"', "null"]) {
    expect(parseOptions(text)).toEqual(DEFAULT_OPTIONS);
  }
});

test("stored choices stay inside what the agent accepts", () => {
  const options = parseOptions(
    JSON.stringify({
      mode: "words",
      characters: {
        length: 100000,
        lowercase: false,
        uppercase: false,
        digits: false,
        symbols: false,
      },
      words: { words: 1, separator: "<script>" },
    }),
  );

  expect(options.mode).toBe("words");
  expect(options.characters.length).toBe(128);
  expect(options.characters.lowercase).toBe(true);
  expect(options.words).toMatchObject({ words: 3, separator: "-" });
});
