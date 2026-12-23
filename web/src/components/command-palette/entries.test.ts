import { expect, test } from "bun:test";
import { search, type Entry } from "./entries";

const entry = (group: Entry["group"], label: string, keywords?: string): Entry => ({
  id: label,
  group,
  label,
  keywords,
  icon: "key",
  color: "",
  run: () => {},
});

const all = [
  entry("Actions", "Lock"),
  entry("Items", "Clock shop"),
  entry("Items", "Bank", "lock.example.com"),
];

test("without a query, items are not listed", () => {
  expect(search(all, "").map((found) => found.label)).toEqual(["Lock"]);
});

test("a title match comes before a keyword match", () => {
  expect(search(all, "lock").map((found) => found.label)).toEqual(["Lock", "Clock shop", "Bank"]);
});
