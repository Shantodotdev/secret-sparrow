import type { ItemKind, ItemSummary } from "../../lib/api";

export type SortOrder = "name" | "recent";

/** An item with the text it is searched by, made once. */
export type Indexed = { item: ItemSummary; haystack: string };

const byName = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** Sorts once per order, so that typing only filters. */
export function indexItems(items: ItemSummary[], order: SortOrder): Indexed[] {
  const sorted = items.toSorted(
    order === "name"
      ? (a, b) => byName.compare(a.title, b.title)
      : (a, b) => b.updated_at - a.updated_at,
  );

  return sorted.map((item) => ({
    item,
    haystack: [item.title, item.subtitle, ...item.hosts, ...item.tags].join("\n").toLowerCase(),
  }));
}

export type Filters = {
  query: string;
  kind: ItemKind | null;
  tag: string | null;
  favorites: boolean;
};

/** The items that pass every filter. Each word of the query has to be found somewhere. */
export function filterItems(index: Indexed[], filters: Filters): ItemSummary[] {
  const words = filters.query.toLowerCase().split(/\s+/).filter(Boolean);
  const found: ItemSummary[] = [];

  for (const { item, haystack } of index) {
    if (filters.favorites && !item.favorite) continue;
    if (filters.kind !== null && item.kind !== filters.kind) continue;
    if (filters.tag !== null && !item.tags.includes(filters.tag)) continue;
    if (words.every((word) => haystack.includes(word))) found.push(item);
  }

  return found;
}

export function allTags(items: ItemSummary[]): string[] {
  return [...new Set(items.flatMap((item) => item.tags))].sort(byName.compare);
}
