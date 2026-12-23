import { useRef, useState, type FormEvent } from "react";
import type { ProjectSummary } from "../../lib/api";
import { useCommand } from "../../lib/use-command";
import { Button } from "../button";
import { Checkbox } from "../checkbox";
import { Field } from "../field";
import { Icon } from "../icon";
import { Input } from "../input";
import { Modal } from "../modal";
import { Select } from "../select";
import { keyNameProblem, valueProblem } from "./rules";
import { SecretField } from "./secret-field";

type AddKeyDialogProps = {
  project: ProjectSummary;
  open: boolean;
  /** The stage chosen at the start. */
  stage: string;
  /** A name filled in already, from a missing key. */
  name: string;
  onClose: () => void;
};

export function AddKeyDialog({ open, onClose, ...rest }: AddKeyDialogProps) {
  const [another, setAnother] = useState(false);

  return (
    <Modal open={open} onClose={onClose} title="Add key">
      {/* Remounted on open and close, so a typed value is not kept. */}
      <AddKeyForm
        key={String(open)}
        {...rest}
        another={another}
        onAnother={setAnother}
        onClose={onClose}
      />
    </Modal>
  );
}

type AddKeyFormProps = Omit<AddKeyDialogProps, "open"> & {
  another: boolean;
  onAnother: (another: boolean) => void;
};

function AddKeyForm(props: AddKeyFormProps) {
  const { project, another, onClose } = props;
  const [stage, setStage] = useState(props.stage);
  const [name, setName] = useState(props.name);
  const [value, setValue] = useState("");
  const [note, setNote] = useState("");
  const [refused, setRefused] = useState<string | null>(null);
  const [added, setAdded] = useState<string | null>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const save = useCommand("save_key", {
    onError: (error) => {
      if (error.code !== "conflict" && error.code !== "invalid") return false;
      setRefused(error.message);
      return true;
    },
  });

  const nameProblem = name ? keyNameProblem(name) : null;
  const problem = valueProblem(value);
  const ready = name !== "" && value !== "" && !nameProblem && !problem;

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (!ready) return;
    const done = await save.run({ project: project.id, stage, name, value, note, create: true });
    if (!done) return;

    if (!another) return onClose();
    setAdded(name);
    setName("");
    setValue("");
    setNote("");
    nameInput.current?.focus();
  };

  return (
    <form onSubmit={add}>
      <div className="grid grid-cols-[minmax(0,1fr)_10rem] gap-3 max-sm:grid-cols-1 max-sm:gap-0">
        <Field label="Name" error={nameProblem ?? refused}>
          <Input
            ref={nameInput}
            mono
            data-autofocus={props.name ? undefined : true}
            value={name}
            maxLength={128}
            onChange={(event) => {
              setName(event.target.value);
              setRefused(null);
            }}
          />
        </Field>
        <Field label="Stage">
          <Select
            label="Stage"
            value={stage}
            options={project.stages.map((entry) => ({ value: entry.name, label: entry.name }))}
            onChange={(next) => {
              setStage(next);
              setRefused(null);
            }}
          />
        </Field>
      </div>
      <SecretField
        label="Value"
        value={value}
        onChange={setValue}
        error={problem}
        autofocus={props.name !== ""}
      />
      <Field label="Note">
        <Input value={note} maxLength={2000} onChange={(event) => setNote(event.target.value)} />
      </Field>

      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <Checkbox checked={another} onChange={props.onAnother}>
          Add another
        </Checkbox>
        <p role="status" className="flex min-w-0 flex-1 items-center gap-1.5 text-sm text-muted">
          {added && (
            <>
              <Icon name="check" className="text-green" />
              <span className="truncate">Added {added}</span>
            </>
          )}
        </p>
        <div className="ml-auto flex gap-2">
          <Button onClick={onClose}>{added ? "Done" : "Cancel"}</Button>
          <Button type="submit" variant="primary" busy={save.busy} disabled={!ready}>
            Add
          </Button>
        </div>
      </div>
    </form>
  );
}
