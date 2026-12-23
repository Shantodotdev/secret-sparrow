import { useState, type FormEvent, type ReactNode } from "react";
import { useCommand } from "../../lib/use-command";
import { Button, type ButtonVariant } from "../button";
import { Field } from "../field";
import { isAcceptable, NewPasswordFields } from "../gates/new-password";
import { useFormError } from "../gates/use-form-error";
import { PasswordInput } from "../input";
import { Modal } from "../modal";

type DialogProps = { open: boolean; onClose: () => void };

type FormDialogProps = DialogProps & {
  title: string;
  children: ReactNode;
};

/** A dialog around a form. The form is remounted each time, so nothing typed is kept. */
export function FormDialog({ open, onClose, title, children }: FormDialogProps) {
  return (
    <Modal open={open} onClose={onClose} title={title} size="sm">
      <div key={String(open)}>{children}</div>
    </Modal>
  );
}

type FormButtonsProps = {
  label: string;
  busy: boolean;
  disabled: boolean;
  onCancel: () => void;
  variant?: ButtonVariant;
};

export function FormButtons({
  label,
  busy,
  disabled,
  onCancel,
  variant = "primary",
}: FormButtonsProps) {
  return (
    <div className="flex justify-end gap-2 pt-1">
      <Button onClick={onCancel}>Cancel</Button>
      <Button type="submit" variant={variant} busy={busy} disabled={disabled}>
        {label}
      </Button>
    </div>
  );
}

/** The master password as proof, with the error of the command under it. */
export function MasterPasswordField({
  value,
  onChange,
  error,
}: {
  value: string;
  onChange: (value: string) => void;
  error: string | null;
}) {
  return (
    <Field label="Master password" error={error}>
      <PasswordInput
        data-autofocus
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </Field>
  );
}

function PasswordForm({ onClose, onDone }: { onClose: () => void; onDone: () => void }) {
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const form = useFormError();
  const change = useCommand("change_password", {
    onDone: () => {
      onDone();
      onClose();
    },
    onError: form.onError,
  });
  const ready = current !== "" && isAcceptable(password, repeat);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (ready) void change.run({ current, new: password });
  };

  return (
    <form onSubmit={submit}>
      <Field label="Current password" error={form.error}>
        <PasswordInput
          data-autofocus
          value={current}
          onChange={(event) => {
            setCurrent(event.target.value);
            form.clear();
          }}
        />
      </Field>
      <NewPasswordFields
        label="New password"
        password={password}
        repeat={repeat}
        onPassword={setPassword}
        onRepeat={setRepeat}
      />
      <FormButtons
        label="Change password"
        busy={change.busy}
        disabled={!ready}
        onCancel={onClose}
      />
    </form>
  );
}

export function PasswordDialog({ open, onClose, onDone }: DialogProps & { onDone: () => void }) {
  return (
    <FormDialog open={open} onClose={onClose} title="Change master password">
      <PasswordForm onClose={onClose} onDone={onDone} />
    </FormDialog>
  );
}

function PinForm({ onClose }: { onClose: () => void }) {
  const [password, setPassword] = useState("");
  const [pin, setPin] = useState("");
  const form = useFormError();
  const set = useCommand("set_pin", { onDone: onClose, onError: form.onError });
  const ready = password !== "" && pin.length >= 4;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (ready) void set.run({ password, pin });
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
      <Field label="New PIN">
        <PasswordInput
          inputMode="numeric"
          value={pin}
          onChange={(event) => {
            setPin(event.target.value);
            form.clear();
          }}
        />
      </Field>
      <FormButtons label="Set PIN" busy={set.busy} disabled={!ready} onCancel={onClose} />
    </form>
  );
}

export function PinDialog({ open, onClose }: DialogProps) {
  return (
    <FormDialog open={open} onClose={onClose} title="Set a PIN">
      <PinForm onClose={onClose} />
    </FormDialog>
  );
}

function SecurityKeyForm({ onClose }: { onClose: () => void }) {
  const [password, setPassword] = useState("");
  const [keyPin, setKeyPin] = useState("");
  const form = useFormError();
  const add = useCommand("add_security_key", { onDone: onClose, onError: form.onError });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.clear();
    if (password) void add.run({ password, key_pin: keyPin || null });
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
      <Field label="Security key PIN, if it has one">
        <PasswordInput value={keyPin} onChange={(event) => setKeyPin(event.target.value)} />
      </Field>
      <p role="status" className="mb-2 h-5 text-sm text-soft">
        {add.busy && "Touch your key"}
      </p>
      <FormButtons label="Add key" busy={add.busy} disabled={!password} onCancel={onClose} />
    </form>
  );
}

export function SecurityKeyDialog({ open, onClose }: DialogProps) {
  return (
    <FormDialog open={open} onClose={onClose} title="Add a security key">
      <SecurityKeyForm onClose={onClose} />
    </FormDialog>
  );
}
