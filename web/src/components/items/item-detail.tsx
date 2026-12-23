import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { ApiError } from "../../lib/api";
import { itemQuery } from "../../lib/queries";
import { EmptyState } from "../empty-state";
import { ErrorState } from "../error-state";
import { PersonalGate } from "../personal-gate";
import { Bone } from "../skeleton";
import { ItemForm } from "./item-form";
import { ItemView } from "./item-view";

type ItemDetailProps = {
  id: string;
  drawer: boolean;
  onDeleted: () => void;
  /** Takes focus to Edit once the item is read. */
  focusEdit: boolean;
  onFocused: () => void;
};

/** The chosen item, read or edited in place. */
export function ItemDetailPane({ id, drawer, onDeleted, focusEdit, onFocused }: ItemDetailProps) {
  const item = useQuery(itemQuery(id));
  const [editing, setEditing] = useState(false);
  const edit = useRef<HTMLButtonElement>(null);
  const wasEditing = useRef(false);
  const padding = drawer ? "" : "p-5";

  useEffect(() => {
    if (wasEditing.current && !editing) edit.current?.focus();
    wasEditing.current = editing;
  }, [editing]);
  useEffect(() => {
    if (!focusEdit || !edit.current) return;
    edit.current.focus();
    onFocused();
  });

  if (item.error instanceof ApiError && item.error.code === "not_found") {
    return <EmptyState icon="search" title="This item is gone" />;
  }
  if (!item.data) {
    if (item.error) {
      return (
        <PersonalGate error={item.error}>
          <ErrorState error={item.error} onRetry={() => void item.refetch()} />
        </PersonalGate>
      );
    }
    return (
      <div className={padding}>
        <DetailSkeleton />
      </div>
    );
  }

  if (editing) {
    return (
      <ItemForm
        kind={item.data.kind}
        item={item.data}
        drawer={drawer}
        onCancel={() => setEditing(false)}
        onSaved={() => setEditing(false)}
      />
    );
  }

  return (
    <div className={`max-w-200 ${padding}`}>
      <ItemView
        item={item.data}
        editRef={edit}
        onEdit={() => setEditing(true)}
        onDeleted={onDeleted}
      />
    </div>
  );
}

function DetailSkeleton() {
  return (
    <div aria-busy="true" aria-label="Loading" className="flex max-w-200 flex-col gap-5">
      <div className="flex items-center gap-3">
        <Bone className="size-11 rounded-md" />
        <div className="flex-1">
          <Bone className="mb-2 h-4 w-40" />
          <Bone className="h-3 w-16" />
        </div>
      </div>
      <div className="divide-y divide-line rounded-lg border border-line bg-raised">
        {["w-32", "w-40", "w-56"].map((width) => (
          <div key={width} className="px-4 py-2.5">
            <Bone className="my-0.5 h-3 w-20" />
            <div className="flex h-control-sm items-center">
              <Bone className={`h-3 ${width}`} />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
