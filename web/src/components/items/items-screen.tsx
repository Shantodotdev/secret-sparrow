import { useQuery } from "@tanstack/react-query";
import { useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { useSplitFits } from "../../lib/hooks";
import { itemsQuery } from "../../lib/queries";
import { EmptyState } from "../empty-state";
import { ErrorState } from "../error-state";
import { Page } from "../page";
import { PageHeader } from "../page-header";
import { PersonalGate } from "../personal-gate";
import { Bone, SkeletonRows } from "../skeleton";
import { SplitView } from "../split-view";
import { ItemDetailPane } from "./item-detail";
import { ItemForm } from "./item-form";
import { ItemList, type Base } from "./item-list";

/** The list of personal items beside the chosen one, for all items or the favorites. */
export function ItemsScreen({ base }: { base: Base }) {
  return (
    <PersonalGate>
      <Page fill>
        <PageHeader title={base === "/items" ? "All items" : "Favorites"} />
        <Split base={base} />
      </Page>
    </PersonalGate>
  );
}

function Split({ base }: { base: Base }) {
  const { itemId } = useParams({ strict: false });
  const search = useSearch({ strict: false });
  const creating = base === "/items" && itemId === undefined ? search.new : undefined;
  const navigate = useNavigate();
  const drawer = !useSplitFits();
  const items = useQuery(itemsQuery);
  const toolbar = useRef<HTMLDivElement>(null);

  // The drawer keeps its content while it slides out.
  const [last, setLast] = useState({ id: itemId, creating });
  if ((itemId || creating) && (last.id !== itemId || last.creating !== creating)) {
    setLast({ id: itemId, creating });
  }
  const shown = drawer && !itemId && !creating ? last : { id: itemId, creating };

  // The item that was just added, whose Edit button takes focus.
  const [created, setCreated] = useState<string>();

  // After the drawer closes, focus must not be left on nothing.
  const closed = drawer && !itemId && !creating && (last.id ?? last.creating) !== undefined;
  useEffect(() => {
    if (!closed) return;
    const timer = window.setTimeout(() => {
      if (document.activeElement === document.body) {
        toolbar.current?.querySelector("input")?.focus();
      }
    }, 250);
    return () => window.clearTimeout(timer);
  }, [closed]);

  const close = () => void navigate({ to: base, search: {} });
  const focusLater = (selector: string) =>
    window.setTimeout(() => toolbar.current?.querySelector<HTMLElement>(selector)?.focus());

  const list = items.data ? (
    <ItemList base={base} items={items.data} selected={itemId} searchRef={toolbar} />
  ) : items.error ? (
    <PersonalGate error={items.error}>
      <ErrorState error={items.error} onRetry={() => void items.refetch()} />
    </PersonalGate>
  ) : (
    <ListSkeleton />
  );

  const detail = shown.creating ? (
    <ItemForm
      key={shown.creating}
      kind={shown.creating}
      drawer={drawer}
      onCancel={() => {
        close();
        focusLater("[aria-haspopup=menu]");
      }}
      onSaved={(id) => {
        setCreated(id);
        void navigate({ to: "/items/$itemId", params: { itemId: id }, search: {} });
      }}
    />
  ) : shown.id ? (
    <ItemDetailPane
      key={shown.id}
      id={shown.id}
      drawer={drawer}
      focusEdit={shown.id === created}
      onFocused={() => setCreated(undefined)}
      onDeleted={() => {
        close();
        focusLater("input");
      }}
    />
  ) : (
    <EmptyState icon="key-round" title="Choose an item" />
  );

  return (
    <SplitView
      label="Item"
      open={itemId !== undefined || creating !== undefined}
      onClose={close}
      list={list}
      detail={detail}
    />
  );
}

function ListSkeleton() {
  return (
    <>
      <div className="flex shrink-0 flex-col gap-2.5 border-b border-line p-3">
        <Bone className="h-control w-full rounded-full" />
        <div className="flex gap-2">
          <Bone className="h-control w-20" />
          <Bone className="h-control w-20" />
          <Bone className="h-control w-24" />
        </div>
      </div>
      <div className="min-h-0 overflow-hidden p-1.5">
        <SkeletonRows rows={10} />
      </div>
    </>
  );
}
