import type { ItemKind, ItemSummary, ProjectSummary } from "../../lib/api";
import { fuzzyRank } from "../../lib/fuzzy";
import type { IconName } from "../icon";

export type Entry = {
  id: string;
  group: "Actions" | "Go to" | "Projects" | "Items";
  label: string;
  /** Extra words to find it by. */
  keywords?: string;
  detail?: string;
  icon: IconName;
  color: string;
  shortcut?: string;
  run: () => void;
};

export const KIND_ICONS: Record<ItemKind, IconName> = {
  login: "key-round",
  note: "note",
  card: "card",
  identity: "identity",
};

/** A row for each project and each of its stages. */
export function projectEntries(
  projects: ProjectSummary[],
  open: (projectId: string, stage: string | null) => void,
): Entry[] {
  return projects.flatMap((project) => [
    {
      id: `project:${project.id}`,
      group: "Projects" as const,
      label: project.name,
      keywords: project.id,
      icon: "folder" as const,
      color: "text-blue",
      run: () => open(project.id, null),
    },
    ...project.stages.map((stage) => ({
      id: `stage:${project.id}:${stage.name}`,
      group: "Projects" as const,
      label: `${project.name} / ${stage.name}`,
      icon: "env" as const,
      color: stage.protected ? "text-red" : "text-cyan",
      run: () => open(project.id, stage.name),
    })),
  ]);
}

export function itemEntries(items: ItemSummary[], open: (id: string) => void): Entry[] {
  return items.map((item) => ({
    id: `item:${item.id}`,
    group: "Items",
    label: item.title,
    keywords: item.hosts.join(" "),
    detail: item.subtitle,
    icon: KIND_ICONS[item.kind],
    color: "text-green",
    run: () => open(item.id),
  }));
}

/**
 * What to list for a query. With none, the actions and places; otherwise the best matches of
 * everything, by title first and by keywords after.
 */
export function search(entries: Entry[], query: string, limit = 40): Entry[] {
  if (query.trim() === "")
    return entries.filter((entry) => entry.group !== "Items").slice(0, limit);

  const byLabel = fuzzyRank(query, entries, (entry) => entry.label);
  const rest = entries.filter((entry) => !byLabel.includes(entry) && entry.keywords);
  const byKeyword = fuzzyRank(query, rest, (entry) => entry.keywords ?? "");

  return [...byLabel, ...byKeyword].slice(0, limit);
}
