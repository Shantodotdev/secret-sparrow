import { useState, type FormEvent, type ReactNode } from "react";
import { reportError } from "../lib/errors";
import { Button } from "./button";
import { Field } from "./field";
import { Input } from "./input";
import { Modal } from "./modal";

type ConfirmDialogProps = {
  open: boolean;
  onClose: () => void;
  title: string;
  /** What will happen, if the title does not say it. */
  children?: ReactNode;
  confirmLabel: string;
  danger?: boolean;
  /** The user has to type this name first. */
  typeToConfirm?: string;
  /** The dialog closes when this resolves. A rejection is reported and it stays open. */
  onConfirm: () => unknown;
};

/** Asks before something that cannot be taken back. Focus starts on Cancel. */
export function ConfirmDialog(props: ConfirmDialogProps) {
  return (
    <Modal open={props.open} onClose={props.onClose} title={props.title} size="sm">
      {/* Remounted each time it opens, so a typed name is never kept. */}
      <ConfirmForm key={String(props.open)} {...props} />
    </Modal>
  );
}

function ConfirmForm({
  onClose,
  children,
  confirmLabel,
  danger,
  typeToConfirm,
  onConfirm,
}: ConfirmDialogProps) {
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const allowed = typeToConfirm === undefined || typed === typeToConfirm;

  const confirm = async (event: FormEvent) => {
    event.preventDefault();
    if (!allowed || busy) return;
    setBusy(true);
    try {
      await onConfirm();
      onClose();
    } catch (error) {
      reportError(error);
    } finally {
      setBusy(false);
    }
  };

  return (
    <form onSubmit={confirm}>
      {children && <div className="mb-4 text-soft">{children}</div>}
      {typeToConfirm !== undefined && (
        <Field label={`Type ${typeToConfirm} to confirm`}>
          <Input value={typed} onChange={(event) => setTyped(event.target.value)} />
        </Field>
      )}
      <div className="flex justify-end gap-2 pt-1">
        <Button data-autofocus onClick={onClose}>
          Cancel
        </Button>
        <Button
          type="submit"
          variant={danger ? "danger" : "primary"}
          busy={busy}
          disabled={!allowed}
        >
          {confirmLabel}
        </Button>
      </div>
    </form>
  );
}
