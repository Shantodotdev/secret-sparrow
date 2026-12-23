import { Link, useNavigate } from "@tanstack/react-router";
import { useLayoutEffect, useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { useStatus } from "../../lib/agent-state";
import { visibleText } from "../../lib/untrusted";
import { useCommand } from "../../lib/use-command";
import { Button, buttonClass } from "../button";
import { Field } from "../field";
import { Input, PasswordInput } from "../input";
import { GateFrame } from "./gate-frame";
import { cursorAfter, formatSecretKey } from "./secret-key";
import { useFormError } from "./use-form-error";

/** The secret key, grouped as printed while it is typed or pasted. */
function SecretKeyInput({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const input = useRef<HTMLInputElement>(null);
  const cursor = useRef<number | null>(null);

  useLayoutEffect(() => {
    if (cursor.current !== null) input.current?.setSelectionRange(cursor.current, cursor.current);
    cursor.current = null;
  }, [value]);

  const change = (event: ChangeEvent<HTMLInputElement>) => {
    const { value: typed, selectionStart } = event.target;
    const next = formatSecretKey(typed);
    if (selectionStart !== null && selectionStart < typed.length) {
      cursor.current = cursorAfter(next, typed.slice(0, selectionStart));
    }
    onChange(next);
  };

  return (
    <Input
      ref={input}
      mono
      autoCapitalize="characters"
      placeholder="SSP1-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX"
      value={value}
      onChange={change}
    />
  );
}

/** Restores a backup file with the key from the recovery kit. */
export function Restore() {
  const { vault } = useStatus();
  const navigate = useNavigate();
  const [path, setPath] = useState("");
  const [secretKey, setSecretKey] = useState("");
  const [password, setPassword] = useState("");
  const form = useFormError();
  const pick = useCommand("pick_file", {
    onDone: (chosen) => {
      if (chosen) setPath(chosen);
      form.clear();
    },
  });
  const restore = useCommand("restore_backup", {
    onDone: () => {
      setSecretKey("");
      setPassword("");
      void navigate({ to: "/" });
    },
    onError: form.onError,
  });
  const ready = path !== "" && secretKey !== "" && password !== "";

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (ready) void restore.run({ path, secret_key: secretKey, password });
  };

  return (
    <GateFrame title="Restore from a backup" width="wide">
      <p className="mb-4 text-center text-sm text-soft [@media(max-height:560px)]:mb-2">
        {vault === "damaged"
          ? "The vault on this computer cannot be read. The damaged file is kept."
          : vault === "missing"
            ? "You need the backup file, your recovery kit and your master password."
            : "The backup replaces the vault on this computer."}
      </p>
      <form onSubmit={submit} className="flex flex-col">
        <Field label="Backup file">
          <Input
            readOnly
            tabIndex={-1}
            value={visibleText(path)}
            title={path || undefined}
            placeholder="No file chosen"
            trailing={
              <Button
                variant="ghost"
                size="sm"
                className="-mr-2"
                autoFocus
                busy={pick.busy}
                onClick={() => void pick.run({ kind: "backup" })}
              >
                Choose file
              </Button>
            }
          />
        </Field>
        <Field label="Secret key">
          <SecretKeyInput
            value={secretKey}
            onChange={(value) => {
              setSecretKey(value);
              form.clear();
            }}
          />
        </Field>
        <Field label="Master password" error={form.error}>
          <PasswordInput
            value={password}
            onChange={(event) => {
              setPassword(event.target.value);
              form.clear();
            }}
          />
        </Field>
        <Button type="submit" variant="primary" busy={restore.busy} disabled={!ready}>
          Restore
        </Button>
      </form>
      {/* A damaged vault has nowhere to go back to. */}
      {vault !== "damaged" && (
        <Link to="/" className={`${buttonClass("ghost", "sm")} mt-2 self-center text-muted!`}>
          Back
        </Link>
      )}
    </GateFrame>
  );
}
