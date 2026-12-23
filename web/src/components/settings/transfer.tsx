import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useState, type FormEvent } from "react";
import type { ItemImportPreview, ItemImportResult, Proof, SkippedItem } from "../../lib/api";
import { useStatus } from "../../lib/agent-state";
import { count } from "../../lib/format";
import { projectsQuery } from "../../lib/queries";
import { openDialog } from "../../lib/ui-state";
import { visibleText } from "../../lib/untrusted";
import { useCommand } from "../../lib/use-command";
import { Button } from "../button";
import { Checkbox } from "../checkbox";
import { Field } from "../field";
import { isAcceptable, NewPasswordFields } from "../gates/new-password";
import { useFormError } from "../gates/use-form-error";
import { Input, PasswordInput } from "../input";
import { Menu } from "../menu";
import { Segmented } from "../segmented";
import { PersonalGate } from "../personal-gate";
import { SkeletonRows } from "../skeleton";
import { Group, Path, Row } from "./parts";
import { FormButtons, FormDialog } from "./security-dialogs";

/** Items the import leaves out, with the reason. */
function Skipped({ items }: { items: SkippedItem[] }) {
  if (items.length === 0) return null;

  return (
    <div className="mt-3">
      <h3 className="mb-1 section-label">Skipped ({items.length})</h3>
      <ul
        tabIndex={0}
        aria-label="Skipped items"
        className="max-h-40 divide-y divide-line overflow-y-auto rounded-md border border-line"
      >
        {items.map((item, index) => (
          <li key={index} className="flex min-w-0 gap-3 px-3 py-1.5 text-sm">
            <span className="min-w-0 flex-1 truncate">{visibleText(item.title)}</span>
            <span className="min-w-0 flex-1 truncate text-right text-muted">
              {visibleText(item.reason)}
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

type ChosenFile = { path: string; preview: ItemImportPreview };

function Preview({ file, onClose }: { file: ChosenFile; onClose: (r?: ItemImportResult) => void }) {
  const [shred, setShred] = useState(true);
  const run = useCommand("import_items", { onDone: onClose });
  const { preview } = file;
  // The agent keeps such a file too: it may be the only copy of what was left out.
  const incomplete = preview.skipped.length > 0;
  const counts = [
    ["Logins", preview.logins],
    ["Notes", preview.notes],
    ["Cards", preview.cards],
    ["Identities", preview.identities],
    ["Duplicates", preview.duplicates],
  ] as const;
  const total = preview.logins + preview.notes + preview.cards + preview.identities;

  return (
    <div className="pt-2.5">
      <dl className="grid grid-cols-[repeat(auto-fit,minmax(90px,1fr))] gap-2">
        {counts.map(([label, value]) => (
          <div key={label} className="rounded-md border border-line px-3 py-2">
            <dt className="truncate text-xs text-muted">{label}</dt>
            <dd className="text-lg tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
      <Skipped items={preview.skipped} />
      <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
        {incomplete ? (
          <p className="text-sm text-soft">The file stays, because parts of it are left out.</p>
        ) : (
          <Checkbox checked={shred} onChange={setShred}>
            Shred the file afterwards
          </Checkbox>
        )}
        <div className="ml-auto flex gap-2">
          <Button onClick={() => onClose()}>Cancel</Button>
          <Button
            variant="primary"
            autoFocus
            busy={run.busy}
            disabled={total === 0}
            onClick={() => void run.run({ path: file.path, shred: shred && !incomplete })}
          >
            Import {count(total, "item")}
          </Button>
        </div>
      </div>
    </div>
  );
}

function Import() {
  const [file, setFile] = useState<ChosenFile | null>(null);
  const [result, setResult] = useState<ItemImportResult | null>(null);
  const [path, setPath] = useState<string | null>(null);
  const pick = useCommand("pick_file");
  const read = useCommand("preview_item_import");

  const choose = async () => {
    const chosen = await pick.run({ kind: "items" });
    if (!chosen) return;
    setResult(null);
    setFile(null);
    setPath(chosen);
    const preview = await read.run({ path: chosen });
    if (preview) setFile({ path: chosen, preview });
    else setPath(null);
  };

  return (
    <Group title="Import">
      <Row
        label="1Password or CSV export"
        detail={path ? <Path>{visibleText(path)}</Path> : ".1pux or .csv"}
      >
        <Button size="sm" icon="upload" busy={pick.busy || read.busy} onClick={() => void choose()}>
          Choose file
        </Button>
      </Row>

      {read.busy && <SkeletonRows rows={3} />}
      {file && (
        <Preview
          file={file}
          onClose={(done) => {
            setFile(null);
            if (done) setResult(done);
            else setPath(null);
          }}
        />
      )}
      {result && (
        <div role="status" className="pt-3">
          <p className="font-medium">
            {count(result.added, "item")} added, {count(result.duplicates, "duplicate")} left out
          </p>
          <p className={`text-sm ${result.shredded ? "text-muted" : "text-yellow"}`}>
            {result.shredded
              ? "The export file is shredded."
              : "The export file is still there. It holds your passwords in plain text."}
          </p>
          <Skipped items={result.skipped} />
        </div>
      )}
    </Group>
  );
}

function ExportForm({ onClose, onDone }: ExportFormProps) {
  const status = useStatus();
  const [folder, setFolder] = useState("");
  const [passphrase, setPassphrase] = useState("");
  const [repeat, setRepeat] = useState("");
  const [method, setMethod] = useState<"password" | "pin">("password");
  const [secret, setSecret] = useState("");
  const form = useFormError();
  const pick = useCommand("pick_folder", { onDone: (chosen) => chosen && setFolder(chosen) });
  const run = useCommand("export", {
    onDone: (result) => {
      onDone(result.files);
      onClose();
    },
    onError: form.onError,
  });
  const ready = folder !== "" && isAcceptable(passphrase, repeat) && secret !== "";

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const proof: Proof = method === "pin" ? { pin: secret } : { password: secret };
    if (ready) void run.run({ folder, passphrase, proof });
  };

  return (
    <form onSubmit={submit}>
      <Field label="Folder">
        <Input
          readOnly
          tabIndex={-1}
          value={visibleText(folder)}
          title={folder || undefined}
          placeholder="No folder chosen"
          trailing={
            <Button
              variant="ghost"
              size="sm"
              className="-mr-2"
              data-autofocus
              busy={pick.busy}
              onClick={() => void pick.run({})}
            >
              Choose
            </Button>
          }
        />
      </Field>
      <NewPasswordFields
        label="Passphrase for the files"
        password={passphrase}
        repeat={repeat}
        onPassword={setPassphrase}
        onRepeat={setRepeat}
      />
      {status.pin_ready && (
        <div className="mb-3">
          <Segmented
            label="Confirm with"
            value={method}
            options={[
              { value: "password", label: "Master password" },
              { value: "pin", label: "PIN" },
            ]}
            onChange={(next) => {
              setMethod(next);
              setSecret("");
              form.clear();
            }}
          />
        </div>
      )}
      <Field label={method === "pin" ? "PIN" : "Master password"} error={form.error}>
        <PasswordInput
          key={method}
          inputMode={method === "pin" ? "numeric" : undefined}
          value={secret}
          onChange={(event) => {
            setSecret(event.target.value);
            form.clear();
          }}
        />
      </Field>
      <FormButtons label="Export" busy={run.busy} disabled={!ready} onCancel={onClose} />
    </form>
  );
}

type ExportFormProps = { onClose: () => void; onDone: (files: string[]) => void };

function Export() {
  const [open, setOpen] = useState(false);
  const [files, setFiles] = useState<string[]>([]);

  return (
    <Group title="Export">
      <Row label="Everything, in standard formats" detail="KeePass and age files">
        <Button size="sm" icon="download" onClick={() => setOpen(true)}>
          Export
        </Button>
      </Row>
      {files.length > 0 && (
        <div role="status" className="pt-3">
          {files.map((file) => (
            <p key={file}>
              <Path>{visibleText(file)}</Path>
            </p>
          ))}
          <p className="mt-1.5 text-sm text-muted">
            The .kdbx file opens in KeePassXC and the .age file with the age tool, both with your
            passphrase.
          </p>
        </div>
      )}
      <FormDialog open={open} onClose={() => setOpen(false)} title="Export">
        <ExportForm onClose={() => setOpen(false)} onDone={setFiles} />
      </FormDialog>
    </Group>
  );
}

/** Env files are imported inside their project. */
function EnvImport() {
  const navigate = useNavigate();
  const projects = useQuery(projectsQuery);

  return (
    <Group title="Env files">
      <Row label="Imported inside a project">
        {projects.data && projects.data.length > 0 && (
          <Menu
            label="Open a project"
            trigger={{ text: "Open project", size: "sm", variant: "secondary" }}
            items={projects.data.map((project) => ({
              label: visibleText(project.name),
              icon: "folder" as const,
              onSelect: () =>
                void navigate({ to: "/projects/$projectId", params: { projectId: project.id } }),
            }))}
          />
        )}
        <Button size="sm" icon="plus" onClick={() => openDialog("new-project")}>
          New project
        </Button>
      </Row>
    </Group>
  );
}

export function TransferSettings() {
  return (
    <>
      <PersonalGate>
        <Import />
        <Export />
      </PersonalGate>
      <EnvImport />
    </>
  );
}
