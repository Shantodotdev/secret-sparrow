import { useState, type ReactNode, type Ref } from "react";
import { api, type FieldView, type ItemDetail } from "../../lib/api";
import { dateOnly, dateTime } from "../../lib/format";
import { useCommand } from "../../lib/use-command";
import { visibleText } from "../../lib/untrusted";
import { Badge } from "../badge";
import { Button } from "../button";
import { ConfirmDialog } from "../confirm-dialog";
import { CopyButton } from "../copy-button";
import { Icon } from "../icon";
import { Menu } from "../menu";
import { RevealValue } from "../reveal-value";
import { ItemTile } from "./item-tile";
import { inSentence, isSecretKind, KINDS } from "./kinds";
import { OneTimeCodeValue } from "./one-time-code";

type ItemViewProps = {
  item: ItemDetail;
  editRef: Ref<HTMLButtonElement>;
  onEdit: () => void;
  onDeleted: () => void;
};

/** One item as it is read: its fields, tags and earlier passwords. */
export function ItemView({ item, editRef, onEdit, onDeleted }: ItemViewProps) {
  const favorite = useCommand("set_favorite");
  const [deleting, setDeleting] = useState(false);
  const title = visibleText(item.title);
  const fields = item.fields.filter((field) => !field.empty);

  return (
    <div className="flex flex-col gap-5">
      <header className="flex items-center gap-3">
        <ItemTile kind={item.kind} title={item.title} large />
        <div className="min-w-0 flex-1">
          <h2 className="line-clamp-2 break-words" title={title}>
            {title}
          </h2>
          <p className="text-sm text-muted">{KINDS[item.kind].label}</p>
        </div>
        <Button
          variant="ghost"
          iconOnly
          icon="star"
          iconClassName={item.favorite ? "fill-current text-yellow" : ""}
          label="Favorite"
          aria-pressed={item.favorite}
          busy={favorite.busy}
          onClick={() => void favorite.run({ id: item.id, favorite: !item.favorite })}
        />
        <Button ref={editRef} icon="edit" onClick={onEdit}>
          Edit
        </Button>
        <Menu
          label="More actions"
          items={[
            { label: "Delete", icon: "trash", danger: true, onSelect: () => setDeleting(true) },
          ]}
        />
      </header>

      {fields.length > 0 && (
        <dl className="divide-y divide-line rounded-lg border border-line bg-raised">
          {fields.map((field) => (
            // A changed item starts masked again.
            <Row key={`${field.id}:${item.updated_at}`} item={item.id} field={field} />
          ))}
        </dl>
      )}

      {item.tags.length > 0 && (
        <ul aria-label="Tags" className="flex flex-wrap gap-1.5">
          {item.tags.map((tag) => (
            <li key={tag} className="flex max-w-full min-w-0">
              <Badge>
                <span className="truncate">{visibleText(tag)}</span>
              </Badge>
            </li>
          ))}
        </ul>
      )}

      {item.history.length > 0 && <History key={item.updated_at} item={item} />}

      <p className="flex flex-wrap gap-x-4 text-xs text-muted">
        <span title={dateTime(item.created_at)}>Created {dateOnly(item.created_at)}</span>
        <span title={dateTime(item.updated_at)}>Changed {dateOnly(item.updated_at)}</span>
      </p>

      <ConfirmDialog
        open={deleting}
        onClose={() => setDeleting(false)}
        title="Delete this item?"
        confirmLabel="Delete"
        danger
        onConfirm={async () => {
          await api.call("delete_item", { id: item.id });
          onDeleted();
        }}
      >
        <p className="break-words">{title} and its password history are removed for good.</p>
      </ConfirmDialog>
    </div>
  );
}

/** A label over a value with its buttons. */
function Entry({ label, children }: { label: ReactNode; children: ReactNode }) {
  return (
    <div className="px-4 py-2.5">
      <dt className="mb-0.5 truncate text-xs font-medium text-muted">{label}</dt>
      <dd className="flex min-h-control-sm min-w-0 items-center gap-0.5">{children}</dd>
    </div>
  );
}

function Row({ item, field }: { item: string; field: FieldView }) {
  const label = visibleText(field.label);
  const name = inSentence(label);
  const value =
    field.kind === "totp" ? (
      <OneTimeCodeValue item={item} field={field.id} />
    ) : isSecretKind(field.kind) ? (
      <RevealValue
        label={name}
        multiline={field.kind === "note"}
        reveal={async () => (await api.call("reveal_field", { id: item, field: field.id })).value}
      />
    ) : (
      <span className="block break-words whitespace-pre-wrap select-text">
        {(field.value ?? "").split("\n").map(visibleText).join("\n")}
      </span>
    );

  return (
    <Entry label={label}>
      <div className="min-w-0 flex-1 wrap-anywhere">{value}</div>
      <CopyButton
        label={field.kind === "totp" ? "Copy one-time code" : `Copy ${name}`}
        copy={() =>
          field.kind === "totp"
            ? api.call("copy_one_time_code", { id: item, field: field.id })
            : api.call("copy_field", { id: item, field: field.id })
        }
      />
    </Entry>
  );
}

function History({ item }: { item: ItemDetail }) {
  const [open, setOpen] = useState(false);

  return (
    <section>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="-ml-1 flex h-control-sm items-center gap-2 rounded-md px-1 text-sm font-medium text-soft hover:text-ink"
      >
        <Icon name={open ? "chevron-down" : "chevron-right"} />
        Password history
        <Badge>{item.history.length}</Badge>
      </button>
      {open && (
        <dl className="mt-2 divide-y divide-line rounded-lg border border-line bg-raised">
          {item.history.map((past, index) => (
            <Entry
              key={index}
              label={`${visibleText(past.label)}, replaced ${dateOnly(past.replaced_at)}`}
            >
              <div className="min-w-0 flex-1">
                <RevealValue
                  label={`earlier password ${index + 1}`}
                  reveal={async () => (await api.call("reveal_past", { id: item.id, index })).value}
                />
              </div>
              <CopyButton
                label={`Copy earlier password ${index + 1}`}
                copy={() => api.call("copy_past", { id: item.id, index })}
              />
            </Entry>
          ))}
        </dl>
      )}
    </section>
  );
}
