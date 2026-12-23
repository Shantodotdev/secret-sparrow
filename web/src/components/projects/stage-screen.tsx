import { useNavigate } from "@tanstack/react-router";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useMemo, useRef, useState, type KeyboardEvent, type Ref } from "react";
import { api, type MaskedKey, type ProjectDetail } from "../../lib/api";
import { reportError } from "../../lib/errors";
import { wrapIndex } from "../../lib/focus";
import { useFocusAfterRemoval, useNow } from "../../lib/hooks";
import { toast } from "../../lib/toast";
import { Badge } from "../badge";
import { Button } from "../button";
import { ConfirmDialog } from "../confirm-dialog";
import { EmptyState } from "../empty-state";
import { Icon } from "../icon";
import { SearchInput } from "../search-input";
import { FilterSelect } from "../select";
import { Bone, SkeletonRows } from "../skeleton";
import { KeyDrawer } from "./key-drawer";
import { KeyColumns, KeyRow, MissingRow } from "./key-row";
import { stageRows, type KeyFilter, type KeySort, type StageRow } from "./keys";
import { useProjectActions } from "./project-actions";

const ROW_HEIGHT = 45;

export function StageSkeleton() {
  return (
    <>
      <div className="flex shrink-0 gap-2">
        <Bone className="h-control w-64 rounded-full" />
        <Bone className="h-control w-28" />
        <Bone className="h-control w-32" />
      </div>
      <div className="min-h-0 flex-1 overflow-hidden panel p-1.5">
        <SkeletonRows rows={8} />
      </div>
    </>
  );
}

type StageScreenProps = {
  project: ProjectDetail;
  stage: string;
  /** The key shown in the drawer. */
  openKey: string | undefined;
};

export function StageScreen({ project, stage, openKey }: StageScreenProps) {
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<KeyFilter>("all");
  const [sort, setSort] = useState<KeySort>("name");
  const [deleting, setDeleting] = useState<{ open: boolean; key: MaskedKey | null }>({
    open: false,
    key: null,
  });
  const now = useNow(60_000);
  const actions = useProjectActions();
  const navigate = useNavigate();
  const entry = project.stages.find((other) => other.name === stage);

  const rows = useMemo(
    () => stageRows(project, stage, { search, filter, sort }, now),
    [project, stage, search, filter, sort, now],
  );
  const toolbar = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const remove = useFocusAfterRemoval(
    rows.map((row) => (row.kind === "key" ? row.key.id : `missing ${row.name}`)),
    (index) => {
      const at = Math.min(index, rows.length - 1);
      const next = list.current?.querySelector<HTMLElement>(`[data-index="${at}"] [data-row]`);
      (next ?? toolbar.current?.querySelector("input"))?.focus();
    },
  );

  const open = (key: string | undefined) =>
    void navigate({
      to: "/projects/$projectId/stages/$stage",
      params: { projectId: project.id, stage },
      search: { key },
      replace: true,
    });
  const copy = async (key: MaskedKey) => {
    try {
      toast.copied((await api.call("copy_key", { id: key.id })).clears_at);
    } catch (error) {
      reportError(error);
    }
  };

  if (!entry) return <EmptyState icon="env" title="Stage not found" />;

  const nothing = stageRows(project, stage, { search: "", filter: "all", sort }, now).length === 0;

  return (
    <>
      <div ref={toolbar} className="flex shrink-0 flex-wrap items-center gap-2">
        <SearchInput label="Search keys" value={search} onChange={setSearch} className="w-64!" />
        <FilterSelect
          label="Show"
          value={filter}
          options={[
            { value: "all", label: "All" },
            { value: "missing", label: "Missing here" },
            { value: "old", label: "Old, over 180 days" },
          ]}
          onChange={setFilter}
        />
        <FilterSelect
          label="Sort"
          value={sort}
          options={[
            { value: "name", label: "Name" },
            { value: "oldest", label: "Oldest first" },
            { value: "newest", label: "Newest first" },
          ]}
          onChange={setSort}
        />
        {entry.protected && (
          <span className="ml-auto">
            <Badge tone="red">
              <Icon name="shield-alert" size={12} />
              Approved every time
            </Badge>
          </span>
        )}
      </div>

      {rows.length > 0 ? (
        <KeyList
          key={`${search} ${filter} ${sort}`}
          ref={list}
          rows={rows}
          onOpen={open}
          onCopy={copy}
          onDelete={(key) => setDeleting({ open: true, key })}
          onAdd={(name) => actions.addKey(stage, name)}
        />
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto panel">
          {nothing ? (
            <EmptyState
              icon="key"
              title="No keys yet"
              action={
                <div className="flex gap-2">
                  <Button icon="upload" onClick={() => actions.importInto(stage)}>
                    Import
                  </Button>
                  <Button icon="plus" onClick={() => actions.addKey(stage)}>
                    Add key
                  </Button>
                </div>
              }
            />
          ) : (
            <EmptyState icon="search" title="No matching keys" />
          )}
        </div>
      )}

      <KeyDrawer
        project={project}
        openKey={project.keys.find((key) => key.id === openKey && key.stage === stage)}
        onClose={() => open(undefined)}
        remove={(id) => remove(id, () => api.call("delete_key", { id }))}
      />
      <ConfirmDialog
        open={deleting.open}
        onClose={() => setDeleting((state) => ({ ...state, open: false }))}
        title="Delete key"
        confirmLabel="Delete"
        danger
        onConfirm={() => {
          const { id } = deleting.key!;
          return remove(id, () => api.call("delete_key", { id }));
        }}
      >
        <span className="break-all">
          <span className="font-mono text-ink">{deleting.key?.name}</span> is removed from {stage}.
        </span>
      </ConfirmDialog>
    </>
  );
}

type KeyListProps = {
  ref: Ref<HTMLDivElement>;
  rows: StageRow[];
  onOpen: (id: string) => void;
  onCopy: (key: MaskedKey) => void;
  onDelete: (key: MaskedKey) => void;
  onAdd: (name: string) => void;
};

/** Only the rows in view are drawn, so the arrow keys scroll before they move focus. */
function KeyList({ ref, rows, onOpen, onCopy, onDelete, onAdd }: KeyListProps) {
  const scroller = useRef<HTMLDivElement>(null);
  const virtual = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
    scrollPaddingStart: 6,
    scrollPaddingEnd: 6,
    paddingStart: 6,
    paddingEnd: 6,
  });

  const move = (event: KeyboardEvent<HTMLDivElement>) => {
    const from = (event.target as HTMLElement).closest<HTMLElement>("[data-index]");
    if (!from || !(event.target as HTMLElement).hasAttribute("data-row")) return;
    const current = Number(from.dataset.index);
    const next = {
      ArrowDown: wrapIndex(current, 1, rows.length),
      ArrowUp: wrapIndex(current, -1, rows.length),
      Home: 0,
      End: rows.length - 1,
    }[event.key];
    if (next === undefined) return;

    event.preventDefault();
    virtual.scrollToIndex(next);
    const focus = () => {
      const row = scroller.current?.querySelector<HTMLElement>(`[data-index="${next}"] [data-row]`);
      if (row) row.focus({ preventScroll: true });
      else requestAnimationFrame(focus);
    };
    requestAnimationFrame(focus);
  };

  return (
    <div ref={ref} className="@container flex min-h-0 flex-1 flex-col overflow-hidden panel">
      <KeyColumns />
      <div ref={scroller} onKeyDown={move} className="min-h-0 flex-1 overflow-y-auto px-1.5">
        <div className="relative" style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map((item) => {
            const row = rows[item.index]!;
            return (
              <div
                key={row.kind === "key" ? row.key.id : `missing ${row.name}`}
                data-index={item.index}
                className="absolute inset-x-0 top-0"
                style={{ transform: `translateY(${item.start}px)` }}
              >
                {row.kind === "key" ? (
                  <KeyRow
                    entry={row.key}
                    onOpen={() => onOpen(row.key.id)}
                    onCopy={() => onCopy(row.key)}
                    onDelete={() => onDelete(row.key)}
                  />
                ) : (
                  <MissingRow name={row.name} stages={row.stages} onAdd={() => onAdd(row.name)} />
                )}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
