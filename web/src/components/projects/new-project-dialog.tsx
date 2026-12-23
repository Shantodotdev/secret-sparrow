import { useNavigate } from "@tanstack/react-router";
import { useState, type FormEvent } from "react";
import { useCommand } from "../../lib/use-command";
import { Button } from "../button";
import { Field } from "../field";
import { Icon } from "../icon";
import { Input } from "../input";
import { Modal } from "../modal";
import { idFrom, MAX_STAGES, slugProblem } from "./rules";

const PRESETS = ["dev", "staging", "prod"];

export function NewProjectDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  return (
    <Modal open={open} onClose={onClose} title="New project">
      <NewProjectForm key={String(open)} onClose={onClose} />
    </Modal>
  );
}

function NewProjectForm({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState("");
  const [typedId, setTypedId] = useState<string | null>(null);
  const [stages, setStages] = useState(PRESETS);
  const [custom, setCustom] = useState<string[]>([]);
  const [stage, setStage] = useState("");
  const [origin, setOrigin] = useState("");
  const [refused, setRefused] = useState<string | null>(null);
  const navigate = useNavigate();
  const add = useCommand("add_project", {
    onError: (error) => {
      if (error.code !== "conflict" && error.code !== "invalid") return false;
      setRefused(error.message);
      return true;
    },
  });

  const id = typedId ?? idFrom(name);
  const chips = [...PRESETS, ...custom];
  const stageProblem = !stage
    ? null
    : (slugProblem(stage) ??
      (chips.length >= MAX_STAGES ? `A project has at most ${MAX_STAGES} stages.` : null));
  const ready = name.trim() !== "" && !slugProblem(id) && stages.length > 0;

  const toggle = (chosen: string) =>
    setStages(chips.filter((other) => (other === chosen) !== stages.includes(other)));
  const addStage = () => {
    if (!stage || stageProblem) return;
    const next = chips.includes(stage) ? chips : [...chips, stage];
    setCustom(next.slice(PRESETS.length));
    setStages(next.filter((other) => other === stage || stages.includes(other)));
    setStage("");
  };

  const create = async (event: FormEvent) => {
    event.preventDefault();
    if (!ready) return;
    const project = await add.run({
      id,
      name: name.trim(),
      origin: origin.trim() || null,
      stages,
    });
    if (!project) return;
    onClose();
    void navigate({ to: "/projects/$projectId", params: { projectId: project.id } });
  };

  return (
    <form onSubmit={create}>
      <Field label="Name">
        <Input
          data-autofocus
          value={name}
          maxLength={80}
          onChange={(event) => {
            setName(event.target.value);
            setRefused(null);
          }}
        />
      </Field>
      <Field label="Id" error={refused ?? (id ? slugProblem(id) : null)}>
        <Input
          mono
          value={id}
          maxLength={64}
          onChange={(event) => {
            setTypedId(event.target.value);
            setRefused(null);
          }}
        />
      </Field>

      <fieldset className="min-w-0">
        <legend className="mb-1.5 text-sm font-medium text-soft">Stages</legend>
        <div className="mb-2 flex flex-wrap gap-2">
          {chips.map((chip) => {
            const chosen = stages.includes(chip);
            return (
              <button
                key={chip}
                type="button"
                aria-pressed={chosen}
                title={chip}
                onClick={() => toggle(chip)}
                className={`inline-flex h-control-sm max-w-full items-center gap-1.5 rounded-full border px-3 text-sm font-medium transition-colors ${chosen ? "border-focus bg-blue-tint text-ink" : "border-line-strong text-muted hover:text-ink"}`}
              >
                <Icon name={chosen ? "check" : "plus"} size={14} />
                <span className="truncate">{chip}</span>
              </button>
            );
          })}
        </div>
        <div className="flex items-start gap-2">
          <Field label="Other stage" hideLabel error={stageProblem} className="flex-1">
            <Input
              placeholder="Other stage"
              value={stage}
              maxLength={64}
              onChange={(event) => setStage(event.target.value)}
              onKeyDown={(event) => {
                if (event.key !== "Enter" || !stage) return;
                event.preventDefault();
                addStage();
              }}
            />
          </Field>
          <Button disabled={!stage || !!stageProblem} onClick={addStage}>
            Add stage
          </Button>
        </div>
      </fieldset>

      <Field label="Origin URL (optional)">
        <Input
          mono
          value={origin}
          maxLength={500}
          onChange={(event) => setOrigin(event.target.value)}
        />
      </Field>
      <div className="flex justify-end gap-2">
        <Button onClick={onClose}>Cancel</Button>
        <Button type="submit" variant="primary" busy={add.busy} disabled={!ready}>
          Create
        </Button>
      </div>
    </form>
  );
}
