import { api, type MaskedKey } from "../../lib/api";
import { useNow } from "../../lib/hooks";
import { Button } from "../button";
import { CopyButton } from "../copy-button";
import { Fingerprint } from "../fingerprint";
import { Icon } from "../icon";
import { ContextMenu } from "../menu";
import { RelativeTime } from "../relative-time";
import { RevealValue } from "../reveal-value";
import { OLD_AFTER_MS } from "./keys";

/* The same columns for every row, so they line up and a revealed value moves nothing. */
const COLUMNS =
  "grid h-row items-center gap-3 rounded-md px-3 grid-cols-[minmax(0,1fr)_11rem_1rem_1.875rem] @min-[600px]:grid-cols-[minmax(0,1fr)_11rem_5rem_6rem_1rem_1.875rem] @min-[780px]:grid-cols-[minmax(0,1fr)_13rem_4rem_5rem_6rem_1rem_1.875rem] @min-[1300px]:grid-cols-[minmax(0,1fr)_22rem_6rem_6rem_8rem_1rem_1.875rem]";

type KeyRowProps = {
  entry: MaskedKey;
  onOpen: () => void;
  onCopy: () => void;
  onDelete: () => void;
};

export function KeyRow({ entry, onOpen, onCopy, onDelete }: KeyRowProps) {
  const now = useNow(60_000);
  const old = now - entry.rotated_at > OLD_AFTER_MS;

  return (
    <ContextMenu
      label={entry.name}
      items={[
        { label: "Open", icon: "key", onSelect: onOpen },
        { label: "Copy value", icon: "copy", onSelect: onCopy },
        "separator",
        { label: "Delete", icon: "trash", danger: true, onSelect: onDelete },
      ]}
    >
      <div className={`relative transition-colors hover:bg-hover ${COLUMNS}`}>
        <button
          type="button"
          data-row
          aria-label={`Open ${entry.name}`}
          className="absolute inset-0 rounded-md -outline-offset-2!"
          onClick={onOpen}
        />
        <span className="pointer-events-none relative flex min-w-0 items-center gap-2.5">
          <span className="pointer-events-auto truncate font-mono text-sm" title={entry.name}>
            {entry.name}
          </span>
          {entry.prefix && (
            <span className="shrink-0 rounded-xs border border-line px-1.5 font-mono text-xs text-muted @max-[780px]:hidden">
              {entry.prefix}
            </span>
          )}
        </span>
        <span className="pointer-events-none relative min-w-0 [&_.select-text]:pointer-events-auto [&_button]:pointer-events-auto">
          <RevealValue
            key={entry.rotated_at}
            label={entry.name}
            reveal={async () => (await api.call("reveal_key", { id: entry.id })).value}
          />
        </span>
        <span className="pointer-events-none relative hidden text-right text-sm text-muted tabular-nums @min-[780px]:block">
          {entry.length}
          <span className="@max-[1300px]:sr-only"> chars</span>
        </span>
        <span className="pointer-events-none relative hidden *:pointer-events-auto @min-[600px]:flex">
          <Fingerprint value={entry.fingerprint} />
        </span>
        <span
          className={`pointer-events-none relative hidden truncate text-sm *:pointer-events-auto @min-[600px]:block ${old ? "text-yellow" : "text-muted"}`}
        >
          <RelativeTime at={entry.rotated_at} />
        </span>
        <span className="pointer-events-none relative text-muted">
          {entry.note && (
            <span role="img" aria-label="Has a note">
              <Icon name="note" />
            </span>
          )}
        </span>
        <span className="relative">
          <CopyButton
            label={`Copy ${entry.name}`}
            copy={() => api.call("copy_key", { id: entry.id })}
          />
        </span>
      </div>
    </ContextMenu>
  );
}

type MissingRowProps = { name: string; stages: string[]; onAdd: () => void };

/** A name that other stages have and this one lacks. */
export function MissingRow({ name, stages, onAdd }: MissingRowProps) {
  return (
    <div className="flex h-row items-center gap-3 rounded-md px-3 hover:bg-hover">
      <span className="min-w-0 truncate font-mono text-sm text-muted" title={name}>
        {name}
      </span>
      <span className="min-w-0 flex-1 truncate text-sm text-muted" title={stages.join(", ")}>
        Missing, set in {stages.join(", ")}
      </span>
      <Button data-row variant="ghost" size="sm" icon="plus" label={`Add ${name}`} onClick={onAdd}>
        Add
      </Button>
    </div>
  );
}
