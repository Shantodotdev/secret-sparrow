import { describe, expect, test } from "bun:test";
import {
  createMatcher,
  matchesChord,
  parseShortcut,
  shortcutKeys,
  type KeyPress,
} from "./shortcuts";

const press = (key: string, held: Partial<KeyPress> = {}): KeyPress => ({
  key,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  ...held,
});
const entry = (keys: string) => ({ keys, chords: parseShortcut(keys) });

describe("shortcuts", () => {
  test("rejects a form it cannot read", () => {
    expect(() => parseShortcut("")).toThrow();
    expect(() => parseShortcut("ctlr+k")).toThrow();
    expect(() => parseShortcut("mod+")).toThrow();
  });

  test("tells a modified key from a plain one", () => {
    const [chord] = parseShortcut("mod+l");
    expect(matchesChord(chord!, press("l", { ctrlKey: true }))).toBe(true);
    expect(matchesChord(chord!, press("l"))).toBe(false);
    expect(matchesChord(chord!, press("L", { ctrlKey: true, shiftKey: true }))).toBe(false);
  });

  test("accepts a symbol typed with Shift", () => {
    expect(matchesChord(parseShortcut("?")[0]!, press("?", { shiftKey: true }))).toBe(true);
  });

  test("completes a sequence only in time", () => {
    const entries = [entry("g h"), entry("h")];
    const match = createMatcher();

    expect(match(entries, press("g"), 0)).toBe("pending");
    expect(match(entries, press("h"), 500)).toBe(entries[0]!);

    expect(match(entries, press("g"), 0)).toBe("pending");
    expect(match(entries, press("h"), 5000)).toBe(entries[1]!);
  });

  test("shows keys by name", () => {
    expect(shortcutKeys("mod+k")).toEqual(["Ctrl", "K"]);
    expect(shortcutKeys("g h")).toEqual(["G", "H"]);
  });
});
