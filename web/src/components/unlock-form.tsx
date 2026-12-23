import { useState, type FormEvent } from "react";
import { useStatus } from "../lib/agent-state";
import { ApiError } from "../lib/api";
import { useNow } from "../lib/hooks";
import { useCommand } from "../lib/use-command";
import { Button } from "./button";
import { Field } from "./field";
import { PasswordInput } from "./input";

type UnlockFormProps = { onUnlocked?: () => void };

/**
 * PIN first while a quick unlock works, the master password otherwise. What goes wrong is shown
 * under the field.
 */
export function UnlockForm({ onUnlocked }: UnlockFormProps) {
  const status = useStatus();
  const [preferPassword, setPreferPassword] = useState(false);
  const [secret, setSecret] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [rollback, setRollback] = useState(false);
  const [retryAt, setRetryAt] = useState<number | null>(null);
  const pin = status.pin_ready && !preferPassword;

  const now = useNow(1000);
  const blockedUntil = retryAt ?? status.retry_at;
  const wait = blockedUntil ? Math.max(0, Math.ceil((blockedUntil - now) / 1000)) : 0;

  const explain = (error: ApiError) => {
    setRetryAt(error.retryAt);
    setRollback(error.code === "rollback");
    setProblem(error.message);
    if (error.code !== "rollback") setSecret("");
    if (error.code === "needs_password") setPreferPassword(true);
    return true;
  };
  const done = () => {
    setSecret("");
    onUnlocked?.();
  };

  const password = useCommand("unlock", { onDone: done, onError: explain });
  const quick = useCommand("unlock_pin", { onDone: done, onError: explain });
  const key = useCommand("unlock_security_key", { onDone: done, onError: explain });
  const busy = password.busy || quick.busy;

  const unlock = (acceptRollback: boolean) => {
    if (!secret || wait > 0) return;
    setProblem(null);
    if (pin) void quick.run({ pin: secret });
    else void password.run({ password: secret, accept_rollback: acceptRollback });
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    unlock(false);
  };

  return (
    <form onSubmit={submit} className="flex w-full flex-col text-left">
      <Field
        label={pin ? "PIN" : "Master password"}
        error={wait > 0 ? `Too many attempts. Try again in ${wait} s.` : problem}
      >
        <PasswordInput
          // A new field for each way, so a typed PIN is not sent as a password.
          key={pin ? "pin" : "password"}
          data-autofocus
          autoFocus
          inputMode={pin ? "numeric" : undefined}
          value={secret}
          onChange={(event) => {
            setSecret(event.target.value);
            setProblem(null);
            setRollback(false);
          }}
        />
      </Field>

      {rollback ? (
        <Button variant="danger" busy={busy} onClick={() => unlock(true)}>
          Unlock anyway
        </Button>
      ) : (
        <Button type="submit" variant="primary" busy={busy} disabled={!secret || wait > 0}>
          Unlock
        </Button>
      )}

      <div className="mt-2 flex min-h-control-sm flex-wrap justify-center gap-1">
        {status.pin_ready && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              setPreferPassword(pin);
              setSecret("");
              setProblem(null);
            }}
          >
            {pin ? "Use password" : "Use PIN"}
          </Button>
        )}
        {status.security_key_ready && (
          <Button
            variant="ghost"
            size="sm"
            icon="usb"
            busy={key.busy}
            onClick={() => void key.run({ key_pin: null })}
          >
            Use security key
          </Button>
        )}
      </div>
    </form>
  );
}
