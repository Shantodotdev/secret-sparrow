import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useRef, useState } from "react";
import type { ActivityEntry } from "../../lib/api";
import { moveBetweenRows } from "../../lib/focus";
import { useNow } from "../../lib/hooks";
import { activityQuery, projectsQuery } from "../../lib/queries";
import { visibleText } from "../../lib/untrusted";
import { Button } from "../button";
import { EmptyState } from "../empty-state";
import { ErrorState } from "../error-state";
import { Page } from "../page";
import { PageHeader } from "../page-header";
import { FilterSelect } from "../select";
import { SkeletonRows } from "../skeleton";
import { EntryRow } from "./entry-row";
import { dayRows, EVENT_GROUPS, filterEntries } from "./sentence";

const PAGE_SIZE = 50;

function Feed({
  entries,
  names,
  onNearEnd,
  loadingMore,
}: {
  entries: ActivityEntry[];
  names: ReadonlyMap<string, string>;
  onNearEnd: () => void;
  loadingMore: boolean;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const now = useNow(60_000);
  const rows = dayRows(entries, now);
  const virtual = useVirtualizer({
    count: rows.length,
    getScrollElement: () => box.current,
    estimateSize: (index) => (rows[index]?.kind === "day" ? 40 : 45),
    getItemKey: (index) => rows[index]?.key ?? index,
    overscan: 12,
  });
  const items = virtual.getVirtualItems();
  const last = items.at(-1)?.index ?? 0;

  useEffect(() => {
    if (last >= rows.length - 10) onNearEnd();
  }, [last, rows.length, onNearEnd]);

  const toggle = (id: string) =>
    setExpanded((all) => {
      const next = new Set(all);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  return (
    <div ref={box} onKeyDown={moveBetweenRows} className="min-h-0 flex-1 overflow-y-auto p-1.5">
      <div className="relative" style={{ height: virtual.getTotalSize() }}>
        {items.map((item) => {
          const row = rows[item.index];
          if (!row) return null;

          return (
            <div
              key={item.key}
              ref={virtual.measureElement}
              data-index={item.index}
              className="absolute inset-x-0 top-0"
              style={{ transform: `translateY(${item.start}px)` }}
            >
              {row.kind === "day" ? (
                <h2 className="flex h-10 items-end px-3 pb-2 section-label">{row.label}</h2>
              ) : (
                <EntryRow
                  entry={row.entry}
                  projectName={names.get(row.entry.project ?? "") ?? null}
                  expanded={expanded.has(row.entry.id)}
                  onToggle={() => toggle(row.entry.id)}
                />
              )}
            </div>
          );
        })}
      </div>
      {loadingMore && <SkeletonRows rows={2} />}
    </div>
  );
}

/** Everything that happened, newest first, loaded in pages. */
export function ActivityScreen() {
  const activity = useInfiniteQuery(activityQuery(PAGE_SIZE));
  const projects = useQuery(projectsQuery);
  const [group, setGroup] = useState("all");
  const [project, setProject] = useState("all");

  const all = activity.data?.pages.flat() ?? [];
  const entries = filterEntries(all, group, project);
  const names = new Map(projects.data?.map((entry) => [entry.id, visibleText(entry.name)]));
  const { hasNextPage, isFetchingNextPage, isFetchNextPageError, fetchNextPage } = activity;
  const loadMore = () => {
    if (hasNextPage && !isFetchingNextPage && !isFetchNextPageError) void fetchNextPage();
  };

  // A filter may match nothing on the pages so far, and then no list asks for more.
  const searching = entries.length === 0 && (hasNextPage ?? false);
  useEffect(() => {
    if (searching) loadMore();
  });

  const clear = () => {
    setGroup("all");
    setProject("all");
  };

  const body = () => {
    if (activity.error && all.length === 0) {
      return <ErrorState error={activity.error} onRetry={() => void activity.refetch()} />;
    }
    if (!activity.data || (searching && !isFetchNextPageError)) {
      return (
        <div className="p-1.5">
          <SkeletonRows rows={10} />
        </div>
      );
    }
    if (all.length === 0) return <EmptyState icon="activity" title="Nothing has happened yet" />;
    if (entries.length === 0) {
      return (
        <EmptyState
          icon="search"
          title="Nothing matches these filters"
          action={
            <Button size="sm" onClick={clear}>
              Clear filters
            </Button>
          }
        />
      );
    }

    return (
      <Feed entries={entries} names={names} onNearEnd={loadMore} loadingMore={isFetchingNextPage} />
    );
  };

  return (
    <Page fill>
      <PageHeader title="Activity" />
      <div className="flex shrink-0 flex-wrap gap-2">
        <FilterSelect
          label="Event type"
          value={group}
          onChange={setGroup}
          options={[{ value: "all", label: "All" }, ...EVENT_GROUPS]}
        />
        <FilterSelect
          label="Project"
          value={project}
          onChange={setProject}
          options={[
            { value: "all", label: "All" },
            ...(projects.data ?? []).map((entry) => ({
              value: entry.id,
              label: visibleText(entry.name),
            })),
          ]}
        />
      </div>
      <section aria-label="Activity" className="flex min-h-0 flex-1 flex-col panel">
        {body()}
      </section>
    </Page>
  );
}
