import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useState, type FormEvent } from "react";
import type { CopyInfo, Overview, Settings } from "../../lib/api";
import { dateTime } from "../../lib/format";
import { copiesQuery, overviewQuery, settingsQuery } from "../../lib/queries";
import { visibleText } from "../../lib/untrusted";
import { useCommand } from "../../lib/use-command";
import { Badge } from "../badge";
import { Button, buttonClass } from "../button";
import { useFormError } from "../gates/use-form-error";
import { RelativeTime } from "../relative-time";
import { Group, Loaded, Path, Row, useDone } from "./parts";
import { FormButtons, FormDialog, MasterPasswordField } from "./security-dialogs";
import { useSaveSettings } from "./use-save-settings";

function BackupFolder({ settings, overview }: { settings: Settings; overview: Overview }) {
  const save = useSaveSettings();
  const [written, setWritten] = useState<string | null>(null);
  const pick = useCommand("pick_folder");
  const backUp = useCommand("back_up_now", { onDone: (result) => setWritten(result.path) });
  const folder = settings.backup_folder;

  const choose = async () => {
    const chosen = await pick.run({});
    if (chosen) save({ backup_folder: chosen });
  };
  const run = async () => {
    // Without a folder yet, the first backup asks for one, and the agent keeps it.
    const chosen = folder ? null : await pick.run({});
    if (folder || chosen) await backUp.run({ folder: chosen ?? null });
  };

  return (
    <Group title="Backup">
      <Row label="Folder" detail={folder ? <Path>{visibleText(folder)}</Path> : "Not chosen"}>
        <Button size="sm" icon="folder" busy={pick.busy} onClick={() => void choose()}>
          Choose
        </Button>
      </Row>
      <Row
        label="Last backup"
        detail={
          overview.last_backup_at === null ? "Never" : <RelativeTime at={overview.last_backup_at} />
        }
      >
        <Button size="sm" variant="primary" busy={backUp.busy} onClick={() => void run()}>
          Back up now
        </Button>
      </Row>
      {written && <Row label="Written to" detail={<Path>{visibleText(written)}</Path>}></Row>}
      <Row label="Restore from a backup file">
        <Link to="/restore" className={buttonClass("secondary", "sm")}>
          Restore
        </Link>
      </Row>
    </Group>
  );
}

function RestoreCopyForm({ copy, onClose }: { copy: CopyInfo; onClose: () => void }) {
  const [password, setPassword] = useState("");
  const form = useFormError();
  const restore = useCommand("restore_copy", { onDone: onClose, onError: form.onError });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (password) void restore.run({ number: copy.number, password });
  };

  return (
    <form onSubmit={submit}>
      <p className="mb-4 text-soft">
        Changes made after {dateTime(copy.written_at)} will be gone from the vault.
      </p>
      <MasterPasswordField
        value={password}
        error={form.error}
        onChange={(value) => {
          setPassword(value);
          form.clear();
        }}
      />
      <FormButtons
        label="Restore this copy"
        variant="danger"
        busy={restore.busy}
        disabled={!password}
        onCancel={onClose}
      />
    </form>
  );
}

function Copies({ copies }: { copies: CopyInfo[] }) {
  const [chosen, setChosen] = useState<CopyInfo | null>(null);
  const [open, setOpen] = useState(false);

  return (
    <Group title="Earlier versions on this computer">
      {copies.length === 0 && <p className="text-muted">None yet</p>}
      {copies.map((copy) => (
        <Row key={copy.number} label={dateTime(copy.written_at)}>
          <Button
            size="sm"
            label={`Restore the version of ${dateTime(copy.written_at)}`}
            onClick={() => {
              setChosen(copy);
              setOpen(true);
            }}
          >
            Restore
          </Button>
        </Row>
      ))}
      <FormDialog open={open} onClose={() => setOpen(false)} title="Restore an earlier version?">
        {chosen && <RestoreCopyForm copy={chosen} onClose={() => setOpen(false)} />}
      </FormDialog>
    </Group>
  );
}

function KitForm({ onClose, onSaved }: { onClose: () => void; onSaved: (path: string) => void }) {
  const [password, setPassword] = useState("");
  const form = useFormError();
  const pick = useCommand("pick_kit_path");
  const save = useCommand("save_recovery_kit", { onError: form.onError });

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!password) return;
    const path = await pick.run({});
    if (!path || !(await save.run({ path, password }))) return;
    onSaved(path);
    onClose();
  };

  return (
    <form onSubmit={submit}>
      <MasterPasswordField
        value={password}
        error={form.error}
        onChange={(value) => {
          setPassword(value);
          form.clear();
        }}
      />
      <FormButtons
        label="Choose where to save"
        busy={pick.busy || save.busy}
        disabled={!password}
        onCancel={onClose}
      />
    </form>
  );
}

function Recovery({ drillDue }: { drillDue: boolean }) {
  const [open, setOpen] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const done = useDone();
  const drill = useCommand("drill_done", { onDone: done.mark });

  return (
    <Group title="Recovery">
      <Row
        label="Recovery kit"
        detail={saved ? <Path>{visibleText(saved)}</Path> : "A printed copy of your secret key"}
      >
        <Button size="sm" icon="download" onClick={() => setOpen(true)}>
          Save again
        </Button>
      </Row>
      <Row
        label="Restore drill"
        detail={
          done.done
            ? "Recorded"
            : "Every 6 months, restore a backup on a spare account with the printed kit."
        }
      >
        <Badge tone={drillDue ? "yellow" : "green"}>{drillDue ? "Due" : "Not due"}</Badge>
        <Button size="sm" busy={drill.busy} onClick={() => void drill.run({})}>
          I did the drill
        </Button>
      </Row>
      <FormDialog open={open} onClose={() => setOpen(false)} title="Save the recovery kit">
        <KitForm onClose={() => setOpen(false)} onSaved={setSaved} />
      </FormDialog>
    </Group>
  );
}

export function BackupSettings() {
  const overview = useQuery(overviewQuery);
  const settings = useQuery(settingsQuery);
  const copies = useQuery(copiesQuery);

  return (
    <Loaded query={overview} skeleton={[3, 2, 3]}>
      {(current) => (
        <>
          <Loaded query={settings} skeleton={[3]}>
            {(values) => <BackupFolder settings={values} overview={current} />}
          </Loaded>
          <Recovery drillDue={current.drill_due} />
          <Loaded query={copies} skeleton={[3]}>
            {(list) => <Copies copies={list} />}
          </Loaded>
        </>
      )}
    </Loaded>
  );
}
