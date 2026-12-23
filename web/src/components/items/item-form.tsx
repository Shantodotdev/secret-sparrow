import { useQuery } from "@tanstack/react-query";
import { useBlocker } from "@tanstack/react-router";
import { useEffect, useMemo, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import type { ItemDetail, ItemKind } from "../../lib/api";
import { needsUnlock } from "../../lib/errors";
import { itemsQuery } from "../../lib/queries";
import { unsavedDraft } from "../../lib/ui-state";
import { useCommand } from "../../lib/use-command";
import { Button } from "../button";
import { Checkbox } from "../checkbox";
import { ConfirmDialog } from "../confirm-dialog";
import { Field } from "../field";
import { Input } from "../input";
import { FormField } from "./form-field";
import {
  addCustom,
  addUrl,
  draftProblem,
  makeDraft,
  MAX_FIELDS,
  toSave,
  type Draft,
  type DraftField,
} from "./form-model";
import { TagsInput } from "./tags-input";
import { KINDS } from "./kinds";
import { allTags } from "./list-model";

type ItemFormProps = {
  kind: ItemKind;
  /** Missing for a new item. */
  item?: ItemDetail;
  /** The form sits in the narrow window's drawer. */
  drawer: boolean;
  onCancel: () => void;
  onSaved: (id: string) => void;
};

/** Adds or changes an item. Leaving with changes asks first. */
export function ItemForm({ kind, item, drawer, onCancel, onSaved }: ItemFormProps) {
  const [initial] = useState(() => makeDraft(kind, item));
  const [draft, setDraft] = useState<Draft>(initial);
  const [problem, setProblem] = useState<ReturnType<typeof draftProblem>>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [discarding, setDiscarding] = useState(false);
  const known = useQuery(itemsQuery).data;
  const tags = useMemo(() => allTags(known ?? []), [known]);
  const title = useRef<HTMLInputElement>(null);

  const dirty = JSON.stringify(draft) !== JSON.stringify(initial);
  // Read by the router outside of rendering.
  const unsaved = useRef(dirty);
  unsaved.current = dirty;

  const blocker = useBlocker({
    shouldBlockFn: ({ current, next }) =>
      unsaved.current &&
      (current.pathname !== next.pathname ||
        JSON.stringify(current.search) !== JSON.stringify(next.search)),
    withResolver: true,
    enableBeforeUnload: false,
  });

  useEffect(() => title.current?.focus(), []);
  useEffect(() => {
    unsavedDraft.set(() => dirty);
    return () => unsavedDraft.set(() => false);
  }, [dirty]);

  const save = useCommand("save_item", {
    onDone: ({ id }) => {
      unsaved.current = false;
      onSaved(id);
    },
    onError: (error) => {
      if (needsUnlock(error)) return false;
      setFailure(error.message);
      return true;
    },
  });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const found = draftProblem(draft);
    setProblem(found);
    setFailure(null);
    if (found) {
      if (found.field === "title") title.current?.focus();
      return;
    }
    void save.run(toSave(draft, kind, item?.id ?? null));
  };

  const cancel = () => (dirty ? setDiscarding(true) : onCancel());

  const escape = (event: KeyboardEvent) => {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    event.stopPropagation();
    cancel();
  };

  const change = (next: DraftField) => {
    setProblem(null);
    setDraft((now) => ({
      ...now,
      fields: now.fields.map((field) => (field.id === next.id ? next : field)),
    }));
  };

  const remove = (id: string) =>
    setDraft((now) => ({ ...now, fields: now.fields.filter((field) => field.id !== id) }));

  return (
    <form onSubmit={submit} onKeyDown={escape} noValidate className="flex min-h-full flex-col">
      <div className={`w-full flex-1 ${drawer ? "" : "max-w-200 px-5 pt-5"}`}>
        <h2 className="mb-4">
          {item ? "Edit" : "New"} {KINDS[kind].label.toLowerCase()}
        </h2>

        <Field label="Title" error={problem?.field === "title" ? problem.message : null}>
          <Input
            ref={title}
            data-autofocus
            maxLength={200}
            value={draft.title}
            onChange={(event) => {
              setProblem(null);
              setDraft({ ...draft, title: event.target.value });
            }}
          />
        </Field>

        {draft.fields.map((field) => (
          <FormField
            key={field.id}
            item={item?.id ?? null}
            field={field}
            error={problem?.field === field.id ? problem.message : null}
            onChange={change}
            onRemove={
              field.custom || (field.kind === "url" && field.id !== "url")
                ? () => remove(field.id)
                : undefined
            }
          />
        ))}

        <div className="mb-5 flex flex-wrap gap-2">
          {kind === "login" && (
            <Button
              size="sm"
              icon="plus"
              disabled={draft.fields.length >= MAX_FIELDS}
              onClick={() => setDraft(addUrl)}
            >
              Website
            </Button>
          )}
          <Button
            size="sm"
            icon="plus"
            disabled={draft.fields.length >= MAX_FIELDS}
            onClick={() => setDraft(addCustom)}
          >
            Field
          </Button>
        </div>

        <Field label="Tags">
          <TagsInput draft={draft} onChange={setDraft} known={tags} />
        </Field>

        <div className="mb-4">
          <Checkbox
            checked={draft.favorite}
            onChange={(favorite) => setDraft({ ...draft, favorite })}
          >
            Favorite
          </Checkbox>
        </div>
      </div>

      <div
        className={`sticky z-10 flex flex-wrap items-center justify-end gap-x-3 gap-y-2 border-t border-line bg-panel py-3 ${drawer ? "-bottom-5 -mx-5 -mb-5 px-5" : "bottom-0 px-5"}`}
      >
        <p role="alert" className="min-w-0 flex-1 basis-40 text-sm text-red">
          {failure}
        </p>
        <Button onClick={cancel}>Cancel</Button>
        <Button type="submit" variant="primary" busy={save.busy}>
          Save
        </Button>
      </div>

      <ConfirmDialog
        open={discarding || blocker.status === "blocked"}
        onClose={() => {
          setDiscarding(false);
          blocker.reset?.();
        }}
        title="Discard your changes?"
        confirmLabel="Discard"
        danger
        onConfirm={() => {
          unsaved.current = false;
          if (blocker.status === "blocked") blocker.proceed();
          else onCancel();
        }}
      />
    </form>
  );
}
