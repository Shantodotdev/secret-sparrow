import { expect, test } from "bun:test";
import type { ItemSummary } from "../../lib/api";
import { filterItems, indexItems } from "./list-model";

const item = (title: string, rest: Partial<ItemSummary> = {}): ItemSummary => ({
  id: title,
  kind: "login",
  title,
  subtitle: "",
  hosts: [],
  tags: [],
  favorite: false,
  has_one_time_code: false,
  updated_at: 0,
  ...rest,
});

const items = [
  item("Account 10", { updated_at: 1 }),
  item("Account 9", { subtitle: "Demo@Example.com", tags: ["work"], updated_at: 2 }),
  item("Bank", { kind: "card", hosts: ["bank.example.com"], favorite: true }),
];
const titles = (found: ItemSummary[]) => found.map((entry) => entry.title);
const none = { query: "", kind: null, tag: null, favorites: false };

test("finds by every searched part, and needs all words", () => {
  const index = indexItems(items, "name");

  expect(titles(filterItems(index, { ...none, query: "demo@ex 9" }))).toEqual(["Account 9"]);
  expect(titles(filterItems(index, { ...none, query: "bank.example" }))).toEqual(["Bank"]);
  expect(titles(filterItems(index, { ...none, query: "work bank" }))).toEqual([]);
});

test("filters combine", () => {
  const index = indexItems(items, "name");

  expect(titles(filterItems(index, { ...none, kind: "card", favorites: true }))).toEqual(["Bank"]);
  expect(titles(filterItems(index, { ...none, tag: "work", favorites: true }))).toEqual([]);
});

test("sorts numbers by value and recent changes first", () => {
  expect(titles(filterItems(indexItems(items, "name"), none))).toEqual([
    "Account 9",
    "Account 10",
    "Bank",
  ]);
  expect(titles(filterItems(indexItems(items, "recent"), none))[0]).toBe("Account 9");
});
