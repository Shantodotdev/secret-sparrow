import { Link, useNavigate } from "@tanstack/react-router";
import { useState, type FormEvent } from "react";
import { useStatus } from "../../lib/agent-state";
import { useCommand } from "../../lib/use-command";
import { Button, buttonClass } from "../button";
import { Field } from "../field";
import { Input, PasswordInput } from "../input";
import { GateFrame } from "./gate-frame";

/** Restores a backup file with the key from the recovery kit. */
export function Restore() {
  const { vault } = useStatus();
  const navigate = useNavigate();
  const [path, setPath] = useState("");
  const [secretKey, setSecretKey] = useState("");
  const [password, setPassword] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const pick = useCommand("pick_file", { onDone: (chosen) => chosen && setPath(chosen) });
  const restore = useCommand("restore_backup", {
    onDone: () => void navigate({ to: "/" }),
    onError: (error) => {
      setProblem(error.message);
      return true;
    },
  });
  const ready = path && secretKey && password;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (ready) void restore.run({ path, secret_key: secretKey, password });
  };

  return (
    <GateFrame title={vault === "damaged" ? "The vault is damaged" : "Restore a backup"}>
      <form onSubmit={submit} className="flex flex-col">
        <Field label="Backup file">
          <Input
            readOnly
            value={path}
            placeholder="No file chosen"
            trailing={
              <Button
                variant="ghost"
                size="sm"
                className="-mr-2"
                busy={pick.busy}
                onClick={() => void pick.run({ kind: "backup" })}
              >
                Choose
              </Button>
            }
          />
        </Field>
        <Field label="Secret key">
          <Input
            mono
            value={secretKey}
            placeholder="SSP1-"
            onChange={(event) => setSecretKey(event.target.value)}
          />
        </Field>
        <Field label="Master password" error={problem}>
          <PasswordInput
            value={password}
            onChange={(event) => {
              setPassword(event.target.value);
              setProblem(null);
            }}
          />
        </Field>
        <Button type="submit" variant="primary" busy={restore.busy} disabled={!ready}>
          Restore
        </Button>
      </form>
      {vault !== "damaged" && (
        <Link to="/" className={`${buttonClass("ghost", "sm")} mt-2 self-center text-muted!`}>
          Back
        </Link>
      )}
    </GateFrame>
  );
}
