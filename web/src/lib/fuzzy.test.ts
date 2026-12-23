import { describe, expect, test } from "bun:test";
import { fuzzyRank, fuzzyScore } from "./fuzzy";

const rank = (query: string, texts: string[]) => fuzzyRank(query, texts, (text) => text);

describe("fuzzy ranking", () => {
  test("drops entries that miss a character", () => {
    expect(rank("gtx", ["GitHub", "Figma"])).toEqual([]);
    expect(fuzzyScore("hub", "GitHub")).not.toBeNull();
  });

  test("puts a prefix before a word start, and both before a middle match", () => {
    expect(rank("ba", ["Northwind Bank", "Sebastian", "Bank of Demo"])).toEqual([
      "Bank of Demo",
      "Northwind Bank",
      "Sebastian",
    ]);
  });

  test("prefers initials to scattered letters", () => {
    expect(rank("ls", ["Calendars", "Lantern Shop"])[0]).toBe("Lantern Shop");
  });

  test("keeps the given order for an empty query", () => {
    expect(rank("  ", ["b", "a"])).toEqual(["b", "a"]);
  });
});
