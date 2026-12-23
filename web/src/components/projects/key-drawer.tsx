import { Link } from "@tanstack/react-router";
import { useRef, useState, type FormEvent, type ReactNode } from "react";
import { api, type MaskedKey, type ProjectDetail } from "../../lib/api";
import { dateTime } from "../../lib/format";
import { useCommand } from "../../lib/use-command";
import { visibleCommand, visibleText } from "../../lib/untrusted";
import { Button } from "../button";
import { ConfirmDialog } from "../confirm-dialog";
import { CopyButton } from "../copy-button";
import { Field } from "../field";
import { Fingerprint } from "../fingerprint";
import { useDiscardGuard } from "../discard-guard";
import { Drawer } from "../modal";
import { RelativeTime } from "../relative-time";
import { RevealValue } from "../reveal-value";
import { Textarea } from "../textarea";
import { sameValue } from "./keys";
import { valueProblem } from "./rules";
import { SecretField } from "./secret-field";

type KeyDrawerProps = {
  project: ProjectDetail;
  /** Undefined closes the drawer. */
  openKey: MaskedKey | undefined;
  onClose: () => void;
  /** Deletes the key; the screen behind looks after focus. */
  remove: (id: string) => Promise<unknown>;
};

export function KeyDrawer({ project, openKey, onClose, remove }: KeyDrawerProps) {
  // Kept while the drawer slides out.
  const [shown, setShown] = useState(openKey);
  if (openKey && openKey !== shown) setShown(openKey);

  return (
    <Drawer open={openKey !== undefined} onClose={onClose} title={shown?.name ?? "Key"}>
      {shown && (
        // Remounted for another key and on close, so no typed or revealed value is kept.
        <KeyDetails
          key={`${shown.id} ${openKey !== undefined}`}
          project={project}
          entry={shown}
          onClose={onClose}
          remove={remove}
        />
      )}
    </Drawer>
  );
}

type KeyDetailsProps = Pick<KeyDrawerProps, "project" | "onClose" | "remove"> & {
  entry: MaskedKey;
};

function KeyDetails({ project, entry, onClose, remove }: KeyDetailsProps) {
  const [deleting, setDeleting] = useState(false);
  const [value, setValue] = useState("");
  const [note, setNote] = useState(entry.note);
  // Closing the drawer is a change of route, so the guard sees every way out.
  const discard = useDiscardGuard(value !== "" || note !== entry.note);
  const same = sameValue(project, entry);
  const runs = project.runs
    .filter((run) => run.stage === entry.stage && run.keys.includes(entry.name))
    .slice(0, 5);

  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-6">
      <Section title={`Value in ${entry.stage}`}>
        {entry.name.length > 36 && (
          <p className="font-mono text-sm break-all text-soft select-text">{entry.name}</p>
        )}
        <div className="flex items-start gap-1 rounded-md border border-line bg-field py-1.5 pr-1.5 pl-3">
          <span className="min-w-0 flex-1 [&>span]:items-start [&>span>span]:py-1.5">
            <RevealValue
              key={entry.rotated_at}
              label={entry.name}
              multiline
              reveal={async () => (await api.call("reveal_key", { id: entry.id })).value}
            />
          </span>
          <CopyButton
            label={`Copy ${entry.name}`}
            copy={() => api.call("copy_key", { id: entry.id })}
          />
        </div>
        <p className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted">
          <span>{entry.length} characters</span>
          <Fingerprint value={entry.fingerprint} />
          {entry.prefix && <span className="font-mono text-xs">{entry.prefix}</span>}
        </p>
      </Section>

      <RotateForm project={project.id} entry={entry} value={value} onChange={setValue} />
      <NoteForm project={project.id} entry={entry} note={note} onChange={setNote} />

      <Section title="Same value in">
        {same.length > 0 ? (
          <ul className="grid gap-1">
            {same.map((other) => (
              <li key={other.id}>
                <Link
                  to="/projects/$projectId/stages/$stage"
                  params={{ projectId: project.id, stage: other.stage }}
                  search={{ key: other.id }}
                  replace
                  className="flex min-w-0 gap-2 rounded-sm text-link hover:underline"
                >
                  <span className="shrink-0">{other.stage}</span>
                  {other.name !== entry.name && (
                    <span className="truncate font-mono text-sm">{other.name}</span>
                  )}
                </Link>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-muted">
            {entry.fingerprint === null ? "Too short to compare" : "No other key"}
          </p>
        )}
      </Section>

      <Section title="Recent runs">
        {runs.length > 0 ? (
          <ul className="grid grid-cols-[minmax(0,1fr)] gap-2.5">
            {runs.map((run, index) => (
              <li key={`${run.at} ${index}`} className="min-w-0">
                <p className="truncate font-mono text-sm" title={visibleCommand(run.command)}>
                  {visibleCommand(run.command)}
                </p>
                <p className="flex min-w-0 gap-2 text-xs text-muted">
                  <RelativeTime at={run.at} />
                  <span className="truncate">{visibleText(run.folder)}</span>
                </p>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-muted">No runs yet</p>
        )}
      </Section>

      <Section title="Dates">
        <dl className="grid grid-cols-[6rem_minmax(0,1fr)] gap-y-1">
          <dt className="text-muted">Added</dt>
          <dd>{dateTime(entry.created_at)}</dd>
          <dt className="text-muted">Rotated</dt>
          <dd>{dateTime(entry.rotated_at)}</dd>
          <dt className="text-muted">Changed</dt>
          <dd>{dateTime(entry.updated_at)}</dd>
        </dl>
      </Section>

      <div className="border-t border-line pt-4">
        <Button icon="trash" className="text-red!" onClick={() => setDeleting(true)}>
          Delete key
        </Button>
      </div>
      <ConfirmDialog
        open={deleting}
        onClose={() => setDeleting(false)}
        title="Delete key"
        confirmLabel="Delete"
        danger
        onConfirm={async () => {
          await remove(entry.id);
          discard.saved();
          onClose();
        }}
      >
        <span className="break-all">
          <span className="font-mono text-ink">{entry.name}</span> is removed from {entry.stage}.
        </span>
      </ConfirmDialog>
      {discard.dialog}
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2">
      <h3 className="section-label">{title}</h3>
      {children}
    </section>
  );
}

type RotateFormProps = {
  project: string;
  entry: MaskedKey;
  value: string;
  onChange: (value: string) => void;
};

function RotateForm({ project, entry, value, onChange }: RotateFormProps) {
  const save = useCommand("save_key");
  const problem = valueProblem(value);
  const form = useRef<HTMLFormElement>(null);

  const rotate = async (event: FormEvent) => {
    event.preventDefault();
    if (!value || problem) return;
    const { stage, name, note } = entry;
    const done = await save.run({ project, stage, name, value, note, create: false });
    if (!done) return;
    onChange("");
    // The button turns off, and focus must stay inside the drawer.
    form.current?.querySelector("textarea")?.focus();
  };

  return (
    <form ref={form} onSubmit={rotate} aria-label="Rotate">
      <SecretField label="New value" value={value} onChange={onChange} error={problem} />
      <div className="flex justify-end">
        <Button type="submit" icon="refresh" busy={save.busy} disabled={!value || !!problem}>
          Rotate
        </Button>
      </div>
    </form>
  );
}

type NoteFormProps = {
  project: string;
  entry: MaskedKey;
  note: string;
  onChange: (note: string) => void;
};

function NoteForm({ project, entry, note, onChange }: NoteFormProps) {
  const save = useCommand("save_key");
  const form = useRef<HTMLFormElement>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (note === entry.note) return;
    const { stage, name } = entry;
    const done = await save.run({ project, stage, name, value: null, note, create: false });
    if (done) form.current?.querySelector("textarea")?.focus();
  };

  return (
    <form ref={form} onSubmit={submit}>
      <Field label="Note">
        <Textarea
          rows={2}
          value={note}
          maxLength={2000}
          onChange={(event) => onChange(event.target.value)}
        />
      </Field>
      <div className="flex justify-end">
        <Button type="submit" busy={save.busy} disabled={note === entry.note}>
          Save note
        </Button>
      </div>
    </form>
  );
}
