import { useNavigate } from "@tanstack/react-router";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  memo,
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type Ref,
} from "react";
import type { ItemKind, ItemSummary } from "../../lib/api";
import { count } from "../../lib/format";
import { useShortcut } from "../../lib/shortcut-registry";
import { visibleText } from "../../lib/untrusted";
import { Button } from "../button";
import { EmptyState } from "../empty-state";
import { Icon } from "../icon";
import { ListRow } from "../list-row";
import { Menu } from "../menu";
import { SearchInput } from "../search-input";
import { FilterSelect } from "../select";
import { ItemTile } from "./item-tile";
import { KIND_LIST, KINDS } from "./kinds";
import { allTags, filterItems, indexItems, type SortOrder } from "./list-model";

const ROW_HEIGHT = 45;

type RowProps = { base: Base; item: ItemSummary; selected: boolean };
// No tag can be this: the core refuses control characters.
const ANY_TAG = "\u0000";

export type Base = "/items" | "/favorites";

type ItemListProps = {
  base: Base;
  items: ItemSummary[];
  selected: string | undefined;
  /** Where focus goes after the detail pane removed what had it. */
  searchRef?: Ref<HTMLDivElement>;
};

/** Search, filters and the rows of the personal items. */
export function ItemList({ base, items, selected, searchRef }: ItemListProps) {
  const favorites = base === "/favorites";
  const navigate = useNavigate();
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<ItemKind | "all">("all");
  const [tag, setTag] = useState(ANY_TAG);
  const [order, setOrder] = useState<SortOrder>("name");
  const typed = useDeferredValue(query);

  const scoped = useMemo(
    () => (favorites ? items.filter((item) => item.favorite) : items),
    [items, favorites],
  );
  const index = useMemo(() => indexItems(scoped, order), [scoped, order]);
  const tags = useMemo(() => allTags(scoped), [scoped]);
  // A tag that no item has any more filters nothing.
  const activeTag = tags.includes(tag) ? tag : ANY_TAG;
  const matching = useCallback(
    (text: string) =>
      filterItems(index, {
        query: text,
        kind: kind === "all" ? null : kind,
        tag: activeTag === ANY_TAG ? null : activeTag,
        favorites,
      }),
    [index, kind, activeTag, favorites],
  );
  const shown = useMemo(() => matching(typed), [matching, typed]);

  const scroller = useRef<HTMLDivElement>(null);
  const virtualizer = useVirtualizer({
    count: shown.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
    paddingStart: 6,
    paddingEnd: 6,
    scrollPaddingStart: 6,
    scrollPaddingEnd: 6,
  });

  // Shows the chosen item when it was opened from somewhere else.
  const revealed = useRef<string>(undefined);
  useEffect(() => {
    if (!selected || revealed.current === selected) return;
    const at = shown.findIndex((item) => item.id === selected);
    if (at === -1) return;
    revealed.current = selected;
    virtualizer.scrollToIndex(at, { align: "auto" });
  }, [selected, shown, virtualizer]);

  // A new search starts at the top.
  useEffect(() => {
    if (scroller.current && typed !== "") scroller.current.scrollTop = 0;
  }, [typed, kind, activeTag, order]);

  const focusRow = (at: number) => {
    virtualizer.scrollToIndex(at, { align: "auto" });
    let tries = 0;
    const focus = () => {
      const row = scroller.current?.querySelector<HTMLElement>(`[data-index="${at}"] [data-row]`);
      if (row) row.focus({ preventScroll: true });
      else if (tries++ < 5) requestAnimationFrame(focus);
    };
    focus();
  };

  const open = (id: string) =>
    void navigate({ to: `${base}/$itemId`, params: { itemId: id }, search: {} });

  const searchKeys = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown" && shown.length > 0) {
      event.preventDefault();
      focusRow(0);
    } else if (event.key === "Enter") {
      event.preventDefault();
      // The rows may still be catching up with the typing.
      const first = matching(query)[0];
      if (first) open(first.id);
    }
  };

  const listKeys = (event: KeyboardEvent) => {
    const row = (event.target as HTMLElement).closest<HTMLElement>("[data-index]");
    if (!row) return;
    const at = Number(row.dataset.index);
    const page = Math.max(1, Math.floor((scroller.current?.clientHeight ?? 0) / ROW_HEIGHT) - 1);
    const next = {
      ArrowDown: at + 1,
      ArrowUp: at - 1,
      PageDown: at + page,
      PageUp: at - page,
      Home: 0,
      End: shown.length - 1,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    focusRow(Math.max(0, Math.min(shown.length - 1, next)));
  };

  const newMenu = useRef<HTMLSpanElement>(null);
  useShortcut(
    favorites
      ? null
      : {
          keys: "n",
          label: "New item",
          group: "This screen",
          run: () => newMenu.current?.querySelector("button")?.click(),
        },
  );

  const create = KIND_LIST.map((name) => ({
    label: KINDS[name].label,
    icon: KINDS[name].icon,
    onSelect: () => void navigate({ to: "/items", search: { new: name } }),
  }));

  const filtered = query !== "" || kind !== "all" || activeTag !== ANY_TAG;
  const clear = () => {
    setQuery("");
    setKind("all");
    setTag(ANY_TAG);
  };

  return (
    <>
      <div className="flex shrink-0 flex-col gap-2.5 border-b border-line p-3">
        <div ref={searchRef} className="flex items-center gap-2">
          <SearchInput
            className="min-w-0 flex-1"
            label="Search items"
            placeholder="Search"
            value={query}
            onChange={setQuery}
            onKeyDown={searchKeys}
          />
          {!favorites && (
            <span ref={newMenu} className="flex shrink-0">
              <Menu
                label="New item"
                trigger={{ text: "New", icon: "plus", variant: "primary" }}
                items={create}
              />
            </span>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <FilterSelect
            label="Type"
            value={kind}
            options={[
              { value: "all", label: "All" },
              ...KIND_LIST.map((name) => ({ value: name, label: KINDS[name].label })),
            ]}
            onChange={setKind}
          />
          <FilterSelect
            label="Tag"
            value={activeTag}
            options={[
              { value: ANY_TAG, label: "All" },
              ...tags.map((name) => ({ value: name, label: visibleText(name) })),
            ]}
            onChange={setTag}
          />
          <FilterSelect
            label="Sort"
            value={order}
            options={[
              { value: "name", label: "Name" },
              { value: "recent", label: "Recent" },
            ]}
            onChange={setOrder}
          />
          <span role="status" className="ml-auto text-xs whitespace-nowrap text-muted tabular-nums">
            {count(shown.length, "item")}
          </span>
        </div>
      </div>

      <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto px-1.5" onKeyDown={listKeys}>
        {shown.length === 0 ? (
          filtered ? (
            <EmptyState
              icon="search"
              title="Nothing matches"
              action={
                <Button size="sm" onClick={clear}>
                  Clear search and filters
                </Button>
              }
            />
          ) : (
            <EmptyState
              icon={favorites ? "star" : "key-round"}
              title={favorites ? "No favorites yet" : "No items yet"}
            />
          )
        ) : (
          <ul
            aria-label="Items"
            className="relative w-full"
            style={{ height: virtualizer.getTotalSize() }}
          >
            {virtualizer.getVirtualItems().map((row) => {
              const item = shown[row.index]!;
              return (
                <li
                  key={item.id}
                  data-index={row.index}
                  aria-setsize={shown.length}
                  aria-posinset={row.index + 1}
                  className="absolute top-0 left-0 w-full"
                  style={{ height: row.size, transform: `translateY(${row.start}px)` }}
                >
                  <ItemRow base={base} item={item} selected={item.id === selected} />
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </>
  );
}

// Rows that did not change are left alone while typing.
const ItemRow = memo(function ItemRow({ base, item, selected }: RowProps) {
  const title = visibleText(item.title);

  return (
    <ListRow
      label={[title, visibleText(item.subtitle)].filter(Boolean).join(", ")}
      selected={selected}
      link={{ to: `${base}/$itemId`, params: { itemId: item.id }, search: {} }}
      leading={<ItemTile kind={item.kind} title={item.title} />}
      title={
        <>
          <span className="block truncate leading-4.5 font-medium">{title}</span>
          <span className="block h-4 truncate text-xs text-muted">
            {visibleText(item.subtitle) || KINDS[item.kind].label}
          </span>
        </>
      }
      meta={
        (item.has_one_time_code || item.favorite) && (
          <>
            {item.has_one_time_code && (
              <span title="Has a one-time code" className="flex">
                <Icon name="clock" size={14} />
                <span className="sr-only">Has a one-time code</span>
              </span>
            )}
            {item.favorite && (
              <span className="flex text-yellow">
                <Icon name="star" size={14} className="fill-current" />
                <span className="sr-only">Favorite</span>
              </span>
            )}
          </>
        )
      }
    />
  );
});
