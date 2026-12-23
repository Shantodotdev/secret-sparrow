import { useNavigate } from "@tanstack/react-router";
import { useRef, useState, type FormEvent } from "react";
import { api, type ProjectDetail, type Stage, type StageSummary } from "../../lib/api";
import { count } from "../../lib/format";
import { useCommand } from "../../lib/use-command";
import { visibleText } from "../../lib/untrusted";
import { Button } from "../button";
import { ConfirmDialog } from "../confirm-dialog";
import { CopyButton } from "../copy-button";
import { Field } from "../field";
import { Input } from "../input";
import { Panel } from "../panel";
import { SkeletonFields } from "../skeleton";
import { Switch } from "../switch";
import { projectToml } from "./keys";
import { isProduction, MAX_STAGES, slugProblem } from "./rules";

export function SettingsSkeleton() {
  return (
    <div className="max-w-200 panel p-4.5">
      <SkeletonFields fields={3} />
    </div>
  );
}

export function SettingsScreen({ project }: { project: ProjectDetail }) {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="flex max-w-200 flex-col gap-4 *:shrink-0">
        <DetailsPanel key={`${project.name}\n${project.origin}`} project={project} />
        <StagesPanel project={project} />
        <FilePanel project={project} />
        <DeletePanel project={project} />
      </div>
    </div>
  );
}

const bare = (stages: StageSummary[]): Stage[] =>
  stages.map(({ name, protected: locked }) => ({ name, protected: locked }));

function DetailsPanel({ project }: { project: ProjectDetail }) {
  const [name, setName] = useState(project.name);
  const [origin, setOrigin] = useState(project.origin ?? "");
  const [refused, setRefused] = useState<string | null>(null);
  const save = useCommand("update_project", {
    onError: (error) => {
      if (error.code !== "invalid") return false;
      setRefused(error.message);
      return true;
    },
  });
  const nameInput = useRef<HTMLInputElement>(null);
  const changed = name.trim() !== project.name || origin.trim() !== (project.origin ?? "");

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!changed || !name.trim()) return;
    const done = await save.run({
      id: project.id,
      name: name.trim(),
      origin: origin.trim() || null,
      stages: bare(project.stages),
    });
    if (done) nameInput.current?.focus();
  };

  return (
    <Panel title="Project">
      <form onSubmit={submit}>
        <Field label="Name" error={refused}>
          <Input
            ref={nameInput}
            value={name}
            maxLength={80}
            onChange={(event) => {
              setName(event.target.value);
              setRefused(null);
            }}
          />
        </Field>
        <Field label="Origin URL">
          <Input
            mono
            value={origin}
            maxLength={500}
            onChange={(event) => {
              setOrigin(event.target.value);
              setRefused(null);
            }}
          />
        </Field>
        <div className="flex justify-end">
          <Button type="submit" busy={save.busy} disabled={!changed || !name.trim()}>
            Save
          </Button>
        </div>
      </form>
    </Panel>
  );
}

function StagesPanel({ project }: { project: ProjectDetail }) {
  const [name, setName] = useState("");
  const [removing, setRemoving] = useState<{ open: boolean; stage: StageSummary | null }>({
    open: false,
    stage: null,
  });
  const save = useCommand("update_project");
  const nameInput = useRef<HTMLInputElement>(null);
  const stages = bare(project.stages);

  const update = (next: Stage[]) =>
    save.run({ id: project.id, name: project.name, origin: project.origin, stages: next });
  const move = (index: number, step: number) => {
    const next = [...stages];
    const [moved] = next.splice(index, 1);
    next.splice(index + step, 0, moved!);
    void update(next);
  };

  const taken = stages.some((stage) => stage.name === name);
  const problem = !name
    ? null
    : stages.length >= MAX_STAGES
      ? `A project has at most ${MAX_STAGES} stages.`
      : (slugProblem(name) ?? (taken ? "There is a stage with this name." : null));

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (!name || problem) return;
    const done = await update([...stages, { name, protected: isProduction(name) }]);
    if (!done) return;
    setName("");
    nameInput.current?.focus();
  };

  return (
    <Panel title="Stages">
      <ul className="mb-3 divide-y divide-line rounded-lg border border-line">
        {project.stages.map((stage, index) => (
          <li key={stage.name} className="flex h-row items-center gap-3 pr-1.5 pl-3">
            <span className="min-w-0 flex-1 truncate" title={stage.name}>
              {stage.name}
            </span>
            <span className="shrink-0 text-sm text-muted tabular-nums max-sm:hidden">
              {count(stage.keys, "key")}
            </span>
            <span
              className="flex shrink-0 items-center gap-2 text-sm text-soft"
              title={isProduction(stage.name) ? "Production is always protected" : undefined}
            >
              <Switch
                label={`Protect ${stage.name}`}
                checked={stage.protected || isProduction(stage.name)}
                disabled={isProduction(stage.name)}
                onChange={(checked) =>
                  void update(
                    stages.map((other) =>
                      other.name === stage.name ? { ...other, protected: checked } : other,
                    ),
                  )
                }
              />
              Protected
            </span>
            <span className="flex shrink-0">
              <Button
                variant="ghost"
                size="sm"
                iconOnly
                icon="chevron-down"
                iconClassName="rotate-180"
                label={`Move ${stage.name} up`}
                disabled={index === 0}
                onClick={() => move(index, -1)}
              />
              <Button
                variant="ghost"
                size="sm"
                iconOnly
                icon="chevron-down"
                label={`Move ${stage.name} down`}
                disabled={index === stages.length - 1}
                onClick={() => move(index, 1)}
              />
              <Button
                variant="ghost"
                size="sm"
                iconOnly
                icon="trash"
                label={`Remove ${stage.name}`}
                disabled={stages.length === 1}
                onClick={() => setRemoving({ open: true, stage })}
              />
            </span>
          </li>
        ))}
      </ul>
      <form onSubmit={add} className="flex items-start gap-2">
        <Field label="New stage" hideLabel error={problem} className="flex-1">
          <Input
            ref={nameInput}
            placeholder="New stage"
            value={name}
            maxLength={64}
            onChange={(event) => setName(event.target.value)}
          />
        </Field>
        <Button type="submit" icon="plus" disabled={!name || !!problem}>
          Add stage
        </Button>
      </form>

      <ConfirmDialog
        open={removing.open}
        onClose={() => setRemoving((state) => ({ ...state, open: false }))}
        title="Remove stage"
        confirmLabel="Remove"
        danger
        onConfirm={() =>
          api.call("update_project", {
            id: project.id,
            name: project.name,
            origin: project.origin,
            stages: stages.filter((stage) => stage.name !== removing.stage?.name),
          })
        }
      >
        <span className="break-words">
          <span className="text-ink">{removing.stage?.name}</span> and its{" "}
          {count(removing.stage?.keys ?? 0, "key")} are deleted.
        </span>
      </ConfirmDialog>
    </Panel>
  );
}

function FilePanel({ project }: { project: ProjectDetail }) {
  const text = projectToml(project);

  return (
    <Panel
      title=".ssp.toml"
      action={<CopyButton label="Copy file" copy={() => api.call("copy_text", { text })} />}
    >
      <pre
        tabIndex={0}
        aria-label="File contents"
        className="max-h-72 overflow-auto rounded-lg border border-line bg-field p-3 font-mono text-sm select-text"
      >
        {text}
      </pre>
    </Panel>
  );
}

function DeletePanel({ project }: { project: ProjectDetail }) {
  const [open, setOpen] = useState(false);
  const navigate = useNavigate();
  const name = visibleText(project.name);

  return (
    <Panel>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2>Delete project</h2>
        <Button icon="trash" className="text-red!" onClick={() => setOpen(true)}>
          Delete
        </Button>
      </div>
      <ConfirmDialog
        open={open}
        onClose={() => setOpen(false)}
        title="Delete project"
        confirmLabel="Delete project"
        danger
        typeToConfirm={name}
        onConfirm={async () => {
          await api.call("delete_project", { id: project.id });
          await navigate({ to: "/" });
        }}
      >
        <span className="break-words">
          <span className="text-ink">{name}</span> and its {count(project.keys.length, "key")} are
          deleted.
        </span>
      </ConfirmDialog>
    </Panel>
  );
}
