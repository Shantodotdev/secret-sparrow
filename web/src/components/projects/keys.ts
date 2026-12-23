import type { MaskedKey, ProjectDetail } from "../../lib/api";

/** A value not changed for this long is called old. */
export const OLD_AFTER_MS = 180 * 24 * 3_600_000;

export type KeyFilter = "all" | "missing" | "old";
export type KeySort = "name" | "oldest" | "newest";

/** A line of a stage's list: a key, or a name that only other stages have. */
export type StageRow =
  { kind: "key"; key: MaskedKey } | { kind: "missing"; name: string; stages: string[] };

const byName = (a: string, b: string) => a.localeCompare(b, "en");

/** The stages that have each key name, in the project's stage order. */
function stagesByName(project: ProjectDetail): Map<string, Map<string, MaskedKey>> {
  const names = new Map<string, Map<string, MaskedKey>>();
  for (const stage of project.stages) {
    for (const key of project.keys.filter((entry) => entry.stage === stage.name)) {
      const stages = names.get(key.name) ?? new Map<string, MaskedKey>();
      names.set(key.name, stages.set(stage.name, key));
    }
  }

  return names;
}

/** The rows of one stage. Missing names come after the keys, sorted by name. */
export function stageRows(
  project: ProjectDetail,
  stage: string,
  { search, filter, sort }: { search: string; filter: KeyFilter; sort: KeySort },
  now: number,
): StageRow[] {
  const wanted = search.trim().toLowerCase();
  const matches = (name: string) => name.toLowerCase().includes(wanted);

  const keys = project.keys
    .filter((key) => key.stage === stage && matches(key.name))
    .filter((key) => filter !== "old" || now - key.rotated_at > OLD_AFTER_MS)
    .sort((a, b) => {
      if (sort === "name") return byName(a.name, b.name);
      const difference = a.rotated_at - b.rotated_at;
      return (sort === "oldest" ? difference : -difference) || byName(a.name, b.name);
    });
  const missing = [...stagesByName(project)]
    .filter(([name, stages]) => !stages.has(stage) && matches(name))
    .sort(([a], [b]) => byName(a, b));

  return [
    ...(filter === "missing" ? [] : keys.map((key) => ({ kind: "key" as const, key }))),
    ...(filter === "old"
      ? []
      : missing.map(([name, stages]) => ({
          kind: "missing" as const,
          name,
          stages: [...stages.keys()],
        }))),
  ];
}

export type CompareCell = {
  key: MaskedKey;
  /** Which set of equal values within the row this is, or null when no other stage has it. */
  group: number | null;
};

export type CompareRow = {
  name: string;
  /** One entry per stage, in order; null where the stage lacks the key. */
  cells: (CompareCell | null)[];
  /** False only when every stage is known to hold the same value. */
  differs: boolean;
};

/** Every key name against every stage. Values without a fingerprint are never called equal. */
export function compareRows(project: ProjectDetail): CompareRow[] {
  return [...stagesByName(project)]
    .sort(([a], [b]) => byName(a, b))
    .map(([name, stages]) => {
      const keys = project.stages.map((stage) => stages.get(stage.name) ?? null);
      const prints = keys.map((key) => key?.fingerprint ?? null);
      const shared = [
        ...new Set(
          prints.filter(
            (print, index) => print !== null && prints.indexOf(print) !== index,
          ) as string[],
        ),
      ];

      return {
        name,
        cells: keys.map((key) => {
          if (!key) return null;
          const group = key.fingerprint === null ? -1 : shared.indexOf(key.fingerprint);
          return { key, group: group < 0 ? null : group };
        }),
        differs: prints[0] === null || prints.some((print) => print !== prints[0]),
      };
    });
}

/** Other keys of the project that hold the same value, by fingerprint. */
export function sameValue(project: ProjectDetail, key: MaskedKey): MaskedKey[] {
  if (key.fingerprint === null) return [];

  return project.keys.filter(
    (other) => other.id !== key.id && other.fingerprint === key.fingerprint,
  );
}

/**
 * The `.ssp.toml` to commit: the project id and the key names of each stage. It holds no values.
 * Ids, stage names and key names are limited to characters that need no escaping.
 */
export function projectToml(project: ProjectDetail): string {
  const stages = project.stages.map((stage) => {
    const names = project.keys
      .filter((key) => key.stage === stage.name)
      .map((key) => key.name)
      .sort(byName);
    const table = stage.name.includes(".") ? `"${stage.name}"` : stage.name;
    const list = names.map((name) => `\n  "${name}",`).join("");

    return `[stages.${table}]\nkeys = [${list}${list && "\n"}]`;
  });

  return `project = "${project.id}"\n\n${stages.join("\n\n")}\n`;
}
