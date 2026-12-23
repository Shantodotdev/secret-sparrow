import { useRef, useState, type FormEvent } from "react";
import { useStatus } from "../lib/agent-state";
import { ApiError } from "../lib/api";
import { useNow } from "../lib/hooks";
import { useCommand } from "../lib/use-command";
import { Button } from "./button";
import { Field } from "./field";
import { Icon } from "./icon";
import { PasswordInput } from "./input";

type UnlockFormProps = { onUnlocked?: () => void };

type Method = "pin" | "password" | "key";

const LABELS: Record<Method, string> = {
  pin: "PIN",
  password: "Master password",
  key: "Security key PIN, if it has one",
};
const SWITCHES: Record<Method, string> = {
  pin: "Use PIN",
  password: "Use password",
  key: "Use security key",
};

/** The older vault needs a decision, with the safe answer focused. */
function RollbackWarning({
  busy,
  onCancel,
  onAccept,
}: {
  busy: boolean;
  onCancel: () => void;
  onAccept: () => void;
}) {
  return (
    <div role="alertdialog" aria-labelledby="rollback-title" className="panel p-4 text-center">
      <span className="mx-auto mb-2 grid size-9 place-items-center rounded-full bg-yellow-tint text-yellow">
        <Icon name="warning" size={18} />
      </span>
      <h2 id="rollback-title" className="mb-2 text-base!">
        This vault is older than the last one seen here
      </h2>
      <p className="mb-4 text-sm text-soft">
        Someone may have put back an old copy. Keys you removed since then could work again.
      </p>
      <div className="flex justify-center gap-2">
        <Button autoFocus data-autofocus onClick={onCancel}>
          Cancel
        </Button>
        <Button variant="danger" busy={busy} onClick={onAccept}>
          Open it anyway
        </Button>
      </div>
    </div>
  );
}

/**
 * Unlocks with the PIN while a quick unlock works, the master password otherwise, or a security
 * key. What goes wrong is shown under the field.
 */
export function UnlockForm({ onUnlocked }: UnlockFormProps) {
  const status = useStatus();
  const [chosen, setChosen] = useState<Method | null>(null);
  const [secret, setSecret] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [rollback, setRollback] = useState(false);
  const [retryAt, setRetryAt] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  const ready: Record<Method, boolean> = {
    pin: status.pin_ready,
    password: true,
    key: status.security_key_ready,
  };
  const method = chosen && ready[chosen] ? chosen : status.pin_ready ? "pin" : "password";

  const now = useNow(500);
  const blockedUntil = Math.max(retryAt, status.retry_at ?? 0);
  const wait = Math.max(0, Math.ceil((blockedUntil - now) / 1000));

  const explain = (error: ApiError) => {
    setRetryAt(error.retryAt ?? 0);
    if (error.code === "rollback") {
      // Only the master password can accept an older vault, so it is kept for the answer.
      if (method === "password") setRollback(true);
      else {
        setChosen("password");
        setSecret("");
        setProblem(error.message);
      }
      return true;
    }

    setRollback(false);
    setSecret("");
    // A countdown says it already.
    setProblem(error.retryAt ? null : error.message);
    if (error.code === "needs_password") setChosen("password");
    input.current?.focus();
    return true;
  };
  const done = () => {
    setSecret("");
    onUnlocked?.();
  };

  const password = useCommand("unlock", { onDone: done, onError: explain });
  const pin = useCommand("unlock_pin", { onDone: done, onError: explain });
  const key = useCommand("unlock_security_key", { onDone: done, onError: explain });
  const busy = password.busy || pin.busy || key.busy;
  const blocked = wait > 0 || (method !== "key" && !secret);

  const unlock = (acceptRollback: boolean) => {
    if (blocked || busy) return;
    setProblem(null);
    if (method === "pin") void pin.run({ pin: secret });
    else if (method === "key") void key.run({ key_pin: secret || null });
    else void password.run({ password: secret, accept_rollback: acceptRollback });
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    unlock(false);
  };

  const switchTo = (next: Method) => {
    setChosen(next);
    setSecret("");
    setProblem(null);
  };

  if (rollback) {
    return (
      <RollbackWarning
        busy={password.busy}
        onAccept={() => unlock(true)}
        onCancel={() => {
          setRollback(false);
          setSecret("");
        }}
      />
    );
  }

  return (
    <form onSubmit={submit} className="flex w-full flex-col text-left">
      <Field
        label={LABELS[method]}
        error={wait > 0 ? `Too many attempts. Try again in ${wait} s.` : problem}
      >
        <PasswordInput
          // A new field for each way, so a typed PIN is not sent as a password.
          key={method}
          ref={input}
          data-autofocus
          autoFocus
          inputMode={method === "pin" ? "numeric" : undefined}
          value={secret}
          onChange={(event) => {
            setSecret(event.target.value);
            setProblem(null);
          }}
        />
      </Field>

      <Button type="submit" variant="primary" busy={busy} disabled={blocked}>
        Unlock
      </Button>

      <p
        role="status"
        className="mt-2 flex h-5 items-center justify-center gap-2 text-sm text-soft"
      >
        {key.busy && (
          <>
            <Icon name="usb" size={14} />
            Touch your key
          </>
        )}
      </p>

      <div className="flex min-h-control-sm flex-wrap justify-center gap-1">
        {(["pin", "password", "key"] as const)
          .filter((other) => other !== method && ready[other])
          .map((other) => (
            <Button key={other} variant="ghost" size="sm" onClick={() => switchTo(other)}>
              {SWITCHES[other]}
            </Button>
          ))}
      </div>
    </form>
  );
}
