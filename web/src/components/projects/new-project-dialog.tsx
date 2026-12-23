import { useNavigate } from "@tanstack/react-router";
import { useState, type FormEvent } from "react";
import { useCommand } from "../../lib/use-command";
import { Button } from "../button";
import { Checkbox } from "../checkbox";
import { Field } from "../field";
import { Input } from "../input";
import { Modal } from "../modal";

const STAGES = ["dev", "staging", "prod"];

/** The id a name suggests: lowercase words joined by hyphens. */
function idFrom(name: string): string {
  return name
    .toLowerCase()
    .replaceAll(/[^a-z0-9]+/g, "-")
    .replaceAll(/^-|-$/g, "")
    .slice(0, 64);
}

export function NewProjectDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  return (
    <Modal open={open} onClose={onClose} title="New project" size="sm">
      <NewProjectForm key={String(open)} onClose={onClose} />
    </Modal>
  );
}

function NewProjectForm({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState("");
  const [stages, setStages] = useState(STAGES);
  const [problem, setProblem] = useState<string | null>(null);
  const navigate = useNavigate();
  const add = useCommand("add_project", {
    onError: (error) => {
      if (error.code !== "conflict" && error.code !== "invalid") return false;
      setProblem(error.message);
      return true;
    },
  });
  const id = idFrom(name);

  const create = async (event: FormEvent) => {
    event.preventDefault();
    const project = await add.run({ id, name: name.trim(), origin: null, stages });
    if (!project) return;
    onClose();
    void navigate({ to: "/projects/$projectId", params: { projectId: project.id } });
  };

  return (
    <form onSubmit={create}>
      <Field label="Name" error={problem}>
        <Input
          data-autofocus
          value={name}
          maxLength={80}
          onChange={(event) => {
            setName(event.target.value);
            setProblem(null);
          }}
        />
      </Field>
      <fieldset className="mb-5">
        <legend className="mb-2 text-sm font-medium text-soft">Stages</legend>
        <div className="flex flex-wrap gap-5">
          {STAGES.map((stage) => (
            <Checkbox
              key={stage}
              checked={stages.includes(stage)}
              onChange={(checked) =>
                setStages(
                  STAGES.filter((other) => (other === stage ? checked : stages.includes(other))),
                )
              }
            >
              {stage}
            </Checkbox>
          ))}
        </div>
      </fieldset>
      <div className="flex justify-end gap-2">
        <Button onClick={onClose}>Cancel</Button>
        <Button
          type="submit"
          variant="primary"
          busy={add.busy}
          disabled={!id || stages.length === 0}
        >
          Create
        </Button>
      </div>
    </form>
  );
}
