import { useEffect, useRef, useState, type FormEvent } from "react";
import type { EnvImportKey, EnvImportPreview, EnvSource, ProjectSummary } from "../../lib/api";
import { useCommand } from "../../lib/use-command";
import { visibleText } from "../../lib/untrusted";
import { Badge, type Tone } from "../badge";
import { Button } from "../button";
import { Checkbox } from "../checkbox";
import { useDiscardGuard } from "../discard-guard";
import { Field } from "../field";
import { Fingerprint } from "../fingerprint";
import { Icon } from "../icon";
import { Modal } from "../modal";
import { Segmented } from "../segmented";
import { Select } from "../select";
import { Textarea } from "../textarea";

/** Far more than any env file; keeps a stray paste from filling the socket. */
const MAX_PASTE = 512 * 1024;

type ImportDialogProps = {
  project: ProjectSummary;
  open: boolean;
  stage: string;
  onClose: () => void;
};

export function ImportDialog({ open, onClose, ...rest }: ImportDialogProps) {
  const [dirty, setDirty] = useState(false);
  const discard = useDiscardGuard(open && dirty);
  const close = () => discard.guard(onClose);

  return (
    <>
      {/* Before the dialog, so that focus goes back to the opener last. */}
      {discard.dialog}
      <Modal open={open} onClose={close} title="Import keys" size="lg">
        {/* Remounted on open and close, so pasted text is not kept. */}
        <ImportForm
          key={String(open)}
          {...rest}
          onDirty={setDirty}
          onCancel={close}
          onClose={onClose}
        />
      </Modal>
    </>
  );
}

type ImportFormProps = Omit<ImportDialogProps, "open"> & {
  onDirty: (dirty: boolean) => void;
  onCancel: () => void;
};

function ImportForm({ project, onDirty, onCancel, onClose, ...props }: ImportFormProps) {
  const [stage, setStage] = useState(props.stage);
  const [from, setFrom] = useState<"file" | "text">("file");
  const [text, setText] = useState("");
  // The stage is the previewed one, which is the only one that may be imported into.
  const [review, setReview] = useState<{
    stage: string;
    source: EnvSource;
    preview: EnvImportPreview;
  } | null>(null);
  const [chosen, setChosen] = useState<string[]>([]);
  const pick = useCommand("pick_file");
  const preview = useCommand("preview_env_import");
  const save = useCommand("import_env");
  const form = useRef<HTMLFormElement>(null);
  const step = useRef(review);
  const wanted = useRef(stage);
  wanted.current = stage;

  const dirty = review ? "text" in review.source : text.trim() !== "";
  useEffect(() => onDirty(dirty), [dirty, onDirty]);

  // A new step replaces the focused control, and focus must stay inside the dialog.
  useEffect(() => {
    if (step.current === review) return;
    step.current = review;
    form.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
  }, [review]);

  const show = async (source: EnvSource): Promise<void> => {
    const into = wanted.current;
    const answer = await preview.run({ project: project.id, stage: into, source });
    if (!answer) return;
    // The stage was changed while this was read: preview the new one instead.
    if (wanted.current !== into) return show(source);
    setReview({ stage: into, source, preview: answer });
    setChosen(answer.keys.filter(canImport).map((key) => key.name));
  };
  const chooseFile = async () => {
    const file = await pick.run({ kind: "env" });
    if (file) await show({ file });
  };
  const back = () => {
    setReview(null);
    setText("");
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!review) {
      if (from === "text" && text.trim()) await show({ text });
      return;
    }
    if (chosen.length === 0) return;
    const done = await save.run({
      project: project.id,
      stage: review.stage,
      source: review.source,
      keys: chosen,
    });
    if (done) onClose();
  };

  if (review) {
    return (
      <form ref={form} onSubmit={submit}>
        <p className="mb-3 flex min-w-0 flex-wrap items-center gap-2 text-sm text-muted">
          <span>Into</span>
          <Badge tone="blue">{review.stage}</Badge>
          {"file" in review.source && (
            <span className="min-w-0 truncate" title={visibleText(review.source.file)}>
              from {visibleText(review.source.file)}
            </span>
          )}
        </p>
        <PreviewTable keys={review.preview.keys} chosen={chosen} onChoose={setChosen} />
        {review.preview.skipped_lines.length > 0 && (
          <p className="mt-2 flex items-start gap-2 text-sm text-yellow">
            <Icon name="warning" className="mt-0.5" />
            <span className="min-w-0 break-words">
              Lines not read: {review.preview.skipped_lines.slice(0, 40).join(", ")}
              {review.preview.skipped_lines.length > 40 && " and more"}
            </span>
          </p>
        )}
        <div className="mt-4 flex justify-between gap-2">
          <Button
            icon="arrow-left"
            data-autofocus={chosen.length === 0 || undefined}
            onClick={back}
          >
            Back
          </Button>
          <Button
            type="submit"
            variant="primary"
            data-autofocus={chosen.length > 0 || undefined}
            busy={save.busy}
            disabled={chosen.length === 0}
          >
            {`Import ${chosen.length}`}
          </Button>
        </div>
      </form>
    );
  }

  return (
    <form ref={form} onSubmit={submit}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <Segmented
          label="Source"
          value={from}
          options={[
            { value: "file", label: "File", icon: "file" },
            { value: "text", label: "Paste", icon: "copy" },
          ]}
          onChange={(next) => {
            setFrom(next);
            setText("");
          }}
        />
        <Field label="Stage" hideLabel className="w-44">
          <Select
            label="Stage"
            value={stage}
            options={project.stages.map((entry) => ({ value: entry.name, label: entry.name }))}
            onChange={setStage}
          />
        </Field>
      </div>

      {from === "file" ? (
        <div className="grid h-40 place-items-center rounded-lg border border-dashed border-line-strong">
          <Button
            icon="folder"
            data-autofocus
            busy={pick.busy || preview.busy}
            onClick={chooseFile}
          >
            Choose file
          </Button>
        </div>
      ) : (
        <Textarea
          mono
          aria-label="Lines to import"
          placeholder="NAME=value"
          value={text}
          maxLength={MAX_PASTE}
          data-autofocus
          autoComplete="off"
          autoCapitalize="off"
          autoCorrect="off"
          data-1p-ignore
          data-lpignore="true"
          className="[&_textarea]:h-40 [&_textarea]:resize-none [&_textarea:not(:placeholder-shown)]:[-webkit-text-security:disc]"
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
            event.preventDefault();
            event.currentTarget.form?.requestSubmit();
          }}
        />
      )}

      <div className="mt-4 flex justify-end gap-2">
        <Button onClick={onCancel}>Cancel</Button>
        <Button
          type="submit"
          variant="primary"
          busy={from === "text" && preview.busy}
          disabled={from === "file" || !text.trim()}
        >
          Preview
        </Button>
      </div>
    </form>
  );
}

const canImport = (key: EnvImportKey) => key.problem === null && key.change !== "unchanged";

const CHANGES: Record<EnvImportKey["change"], { label: string; tone: Tone }> = {
  added: { label: "New", tone: "green" },
  changed: { label: "Changed", tone: "yellow" },
  unchanged: { label: "Same", tone: "neutral" },
};

type PreviewTableProps = {
  keys: EnvImportKey[];
  chosen: string[];
  onChoose: (chosen: string[]) => void;
};

function PreviewTable({ keys, chosen, onChoose }: PreviewTableProps) {
  const possible = keys.filter(canImport).map((key) => key.name);

  if (keys.length === 0) {
    return <p className="rounded-lg border border-line p-6 text-center text-soft">No keys found</p>;
  }

  return (
    <div className="max-h-[min(22rem,40vh)] overflow-auto rounded-lg border border-line">
      <table className="w-full table-fixed text-left">
        <thead className="sticky top-0 z-10 bg-raised">
          <tr className="h-9 section-label">
            <th className="w-10 pl-3">
              <Checkbox
                aria-label="Select all"
                checked={possible.length > 0 && chosen.length === possible.length}
                disabled={possible.length === 0}
                onChange={(checked) => onChoose(checked ? possible : [])}
              />
            </th>
            <th>Name</th>
            <th className="w-22">Change</th>
            <th className="w-52">Fingerprint</th>
          </tr>
        </thead>
        <tbody>
          {keys.map((key, index) => (
            <tr key={`${index} ${key.name}`} className="h-row border-t border-line">
              <td className="pl-3">
                <Checkbox
                  aria-label={`Import ${visibleText(key.name)}`}
                  checked={canImport(key) && chosen.includes(key.name)}
                  disabled={!canImport(key)}
                  onChange={(checked) =>
                    onChoose(
                      checked ? [...chosen, key.name] : chosen.filter((name) => name !== key.name),
                    )
                  }
                />
              </td>
              <td className="py-1.5 pr-3">
                <span className="block truncate font-mono text-sm" title={visibleText(key.name)}>
                  {visibleText(key.name)}
                </span>
                {key.problem && (
                  <span className="block text-xs break-words text-red">
                    {visibleText(key.problem)}
                  </span>
                )}
              </td>
              <td>
                <Badge tone={key.problem ? "red" : CHANGES[key.change].tone}>
                  {key.problem ? "Refused" : CHANGES[key.change].label}
                </Badge>
              </td>
              <td>
                <span className="flex items-center gap-1.5">
                  {key.change === "changed" && (
                    <>
                      <Fingerprint value={key.current_fingerprint} />
                      <Icon name="arrow-right" size={14} className="text-muted" />
                    </>
                  )}
                  <Fingerprint value={key.fingerprint} />
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
