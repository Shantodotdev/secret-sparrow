import { expect, test } from "bun:test";
import type { ActivityEntry } from "../../lib/api";
import { dayRows, filterEntries, sentence } from "./sentence";

function entry(change: Partial<ActivityEntry>): ActivityEntry {
  return {
    id: "1",
    at: 0,
    event: "run_allowed",
    project: "lantern-shop",
    stage: "dev",
    command: [],
    folder: null,
    keys: [],
    program: null,
    detail: null,
    ...change,
  };
}

test("a run is described by its command, keys and place", () => {
  const run = entry({ command: ["/bin/bun", "run", "dev"], keys: ["A", "B"] });

  expect(sentence(run, "Lantern Shop")).toBe("bun run dev got 2 keys of Lantern Shop, dev");
  expect(sentence({ ...run, event: "run_denied" }, null)).toBe(
    "bun run dev was denied for lantern-shop, dev",
  );
});

test("entries without a project or command still read as a sentence", () => {
  const bare = entry({ project: null, stage: null });

  expect(sentence(bare, null)).toBe("A command was allowed");
  expect(sentence({ ...bare, event: "locked", detail: "Screen locked" }, null)).toBe(
    "Locked: Screen locked",
  );
  expect(sentence({ ...bare, event: "imported", detail: "236 items" }, null)).toBe(
    "Imported: 236 items",
  );
});

test("text from outside is written out", () => {
  const hostile = entry({ event: "key_added", keys: ["A\u202EB"], project: "p\u200B" });

  expect(sentence(hostile, null)).toBe("A\\u{202e}B added to p\\u{200b}, dev");
});

test("filters combine and days get one heading each", () => {
  const day = 24 * 3_600_000;
  const now = new Date(2026, 11, 23, 12).getTime();
  const entries = [
    entry({ id: "a", at: now }),
    entry({ id: "b", at: now - 1, event: "locked", project: null }),
    entry({ id: "c", at: now - day, project: "other" }),
  ];

  expect(filterEntries(entries, "runs", "lantern-shop").map((found) => found.id)).toEqual(["a"]);
  expect(filterEntries(entries, "all", "all")).toHaveLength(3);
  expect(
    dayRows(entries, now).map((row) => (row.kind === "day" ? row.label : row.entry.id)),
  ).toEqual(["Today", "a", "b", "Yesterday", "c"]);
});
