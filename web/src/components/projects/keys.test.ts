import { describe, expect, test } from "bun:test";
import type { MaskedKey, ProjectDetail } from "../../lib/api";
import { compareRows, OLD_AFTER_MS, projectToml, sameValue, stageRows } from "./keys";
import { idFrom, keyNameProblem, slugProblem, valueProblem } from "./rules";

const key = (
  stage: string,
  name: string,
  fingerprint: string | null,
  rotated_at = 0,
): MaskedKey => ({
  id: `${stage}-${name}`,
  stage,
  name,
  prefix: null,
  length: fingerprint ? 20 : 4,
  fingerprint,
  note: "",
  created_at: 0,
  rotated_at,
  updated_at: rotated_at,
});

const project: ProjectDetail = {
  id: "demo",
  name: "Demo",
  origin: null,
  created_at: 0,
  runs: [],
  stages: ["dev", "staging", "eu.prod"].map((name) => ({ name, protected: false, keys: 0 })),
  keys: [
    key("dev", "SAME", "aaaaaaaa", OLD_AFTER_MS),
    key("staging", "SAME", "aaaaaaaa"),
    key("eu.prod", "SAME", "aaaaaaaa"),
    key("dev", "SHORT", null),
    key("staging", "SHORT", null),
    key("eu.prod", "SHORT", null),
    key("staging", "ONLY_STAGING", "bbbbbbbb"),
  ],
};

describe("compare", () => {
  const rows = compareRows(project);
  const row = (name: string) => rows.find((entry) => entry.name === name)!;

  test("values without a fingerprint are never shown as equal", () => {
    expect(row("SHORT").differs).toBe(true);
    expect(row("SHORT").cells.map((cell) => cell?.group)).toEqual([null, null, null]);
  });

  test("a missing stage is a difference, and equal values share a group", () => {
    expect(row("ONLY_STAGING").differs).toBe(true);
    expect(row("ONLY_STAGING").cells[0]).toBeNull();
    expect(row("SAME").differs).toBe(false);
    expect(row("SAME").cells.map((cell) => cell?.group)).toEqual([0, 0, 0]);
  });

  test("short values are not listed as the same value", () => {
    expect(sameValue(project, project.keys[3]!)).toEqual([]);
  });
});

describe("a stage's rows", () => {
  const view = { search: "", filter: "all", sort: "name" } as const;
  const names = (filter: "all" | "missing" | "old") =>
    stageRows(project, "dev", { ...view, filter }, 2 * OLD_AFTER_MS + 1).map((row) =>
      row.kind === "key" ? row.key.name : `missing ${row.name}`,
    );

  test("lists what only other stages have, last", () => {
    expect(names("all")).toEqual(["SAME", "SHORT", "missing ONLY_STAGING"]);
    expect(names("missing")).toEqual(["missing ONLY_STAGING"]);
    expect(names("old")).toEqual(["SAME", "SHORT"]);
  });
});

test("the project file quotes a stage name with a dot, so it stays one key", () => {
  expect(projectToml(project)).toContain('[stages."eu.prod"]\nkeys = [\n  "SAME",');
});

describe("input rules", () => {
  test("refuses what the agent refuses", () => {
    for (const name of ["", "1A", "A-B", "A=B", "LD_PRELOAD", "PATH", "É", "A".repeat(129)]) {
      expect(keyNameProblem(name)).not.toBeNull();
    }
    expect(keyNameProblem("NODE_ENV")).toBeNull();
    expect(slugProblem("Prod")).not.toBeNull();
    expect(slugProblem("-dev")).not.toBeNull();
    expect(valueProblem("é".repeat(40_000))).not.toBeNull();
  });

  test("a suggested id is always a valid one", () => {
    for (const name of ["My App!", `${"a".repeat(63)} b`, "--x--"]) {
      expect(slugProblem(idFrom(name))).toBeNull();
    }
  });
});
