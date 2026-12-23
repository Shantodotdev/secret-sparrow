import { Link, useNavigate } from "@tanstack/react-router";
import { useEffect, useState, type FormEvent } from "react";
import { useStatus } from "../../lib/agent-state";
import { api, type Strength } from "../../lib/api";
import { useCommand } from "../../lib/use-command";
import { Button, buttonClass } from "../button";
import { Field } from "../field";
import { PasswordInput } from "../input";
import { StrengthMeter } from "../strength-meter";
import { GateFrame } from "./gate-frame";

const MIN_SCORE = 3;

/** How strong the password is, asked from the agent as it is typed. */
function useStrength(password: string): Strength | null {
  const [strength, setStrength] = useState<Strength | null>(null);

  useEffect(() => {
    if (!password) return setStrength(null);
    let current = true;
    const timer = window.setTimeout(() => {
      api.call("strength", { password }).then(
        (answer) => current && setStrength(answer),
        () => current && setStrength(null),
      );
    }, 150);

    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [password]);

  return strength;
}

function CreateVault() {
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const strength = useStrength(password);
  const create = useCommand("create_vault");
  const strong = (strength?.score ?? 0) >= MIN_SCORE;
  const differ = repeat !== "" && repeat !== password;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (strong && repeat === password) void create.run({ password });
  };

  return (
    <GateFrame title="Create your vault">
      <form onSubmit={submit} className="flex flex-col">
        <Field label="Master password">
          <PasswordInput
            autoFocus
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
        </Field>
        <div className="-mt-3 mb-4">
          <StrengthMeter score={strength?.score ?? null} />
          <p className="mt-1.5 min-h-8 text-xs text-muted">{strength?.advice}</p>
        </div>
        <Field label="Repeat password" error={differ ? "The passwords differ." : null}>
          <PasswordInput value={repeat} onChange={(event) => setRepeat(event.target.value)} />
        </Field>
        <Button
          type="submit"
          variant="primary"
          busy={create.busy}
          disabled={!strong || repeat !== password}
        >
          Create vault
        </Button>
      </form>
      <Link to="/restore" className={`${buttonClass("ghost", "sm")} mt-2 self-center text-muted!`}>
        Restore a backup
      </Link>
    </GateFrame>
  );
}

function RecoveryKit() {
  const navigate = useNavigate();
  const [saved, setSaved] = useState<string | null>(null);
  const pick = useCommand("pick_kit_path");
  const save = useCommand("save_recovery_kit");

  const saveKit = async () => {
    const path = await pick.run({});
    if (path && (await save.run({ path, password: null }))) setSaved(path);
  };

  return (
    <GateFrame title="Save your recovery kit">
      <p className="mb-2 text-center text-soft">
        It is the only way back if you lose this computer.
      </p>
      <p className="mb-5 min-h-10 text-center text-xs break-all text-muted">{saved}</p>
      {saved ? (
        <Button variant="primary" autoFocus onClick={() => void navigate({ to: "/" })}>
          Open vault
        </Button>
      ) : (
        <Button
          variant="primary"
          icon="download"
          autoFocus
          busy={pick.busy || save.busy}
          onClick={saveKit}
        >
          Save recovery kit
        </Button>
      )}
    </GateFrame>
  );
}

/** The first run: make a vault, then save the recovery kit. */
export function Onboarding() {
  return useStatus().vault === "missing" ? <CreateVault /> : <RecoveryKit />;
}
