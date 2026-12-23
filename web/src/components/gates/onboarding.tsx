import { Link, Navigate, useNavigate } from "@tanstack/react-router";
import { useRef, useState, type FormEvent } from "react";
import { useStatus } from "../../lib/agent-state";
import { openDialog } from "../../lib/ui-state";
import { useCommand } from "../../lib/use-command";
import { visibleText } from "../../lib/untrusted";
import { Button, buttonClass } from "../button";
import { Field } from "../field";
import { PasswordInput } from "../input";
import { GateFrame } from "./gate-frame";
import { isAcceptable, NewPasswordFields } from "./new-password";
import { useFormError } from "./use-form-error";

const STEPS = ["welcome", "password", "kit", "pin", "import"] as const;
type Step = (typeof STEPS)[number];

/** Quiet marks for how far the first run is. */
function Progress({ step }: { step: Step }) {
  const current = STEPS.indexOf(step);

  return (
    <div
      role="progressbar"
      aria-label="Setup"
      aria-valuemin={1}
      aria-valuemax={STEPS.length}
      aria-valuenow={current + 1}
      className="flex gap-1.5"
    >
      {STEPS.map((name, index) => (
        <span
          key={name}
          className={`h-1 w-6 rounded-full ${index <= current ? "bg-focus" : "bg-selected"}`}
        />
      ))}
    </div>
  );
}

function Welcome({ onStart }: { onStart: () => void }) {
  return (
    <GateFrame title="Secret Sparrow" top={<Progress step="welcome" />}>
      <p className="mb-6 text-center text-soft">
        Passwords and project secrets, encrypted on this computer.
      </p>
      <Button variant="primary" autoFocus onClick={onStart}>
        Create a vault
      </Button>
      <Link to="/restore" className={`${buttonClass("secondary")} mt-2.5`}>
        Restore from a backup
      </Link>
    </GateFrame>
  );
}

function MasterPassword({ onCreated }: { onCreated: (password: string) => void }) {
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const create = useCommand("create_vault");
  const acceptable = isAcceptable(password, repeat);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (acceptable && (await create.run({ password }))) onCreated(password);
  };

  return (
    <GateFrame title="Master password" logo={false} top={<Progress step="password" />}>
      <form onSubmit={submit} className="flex flex-col">
        <NewPasswordFields
          label="Master password"
          password={password}
          repeat={repeat}
          onPassword={setPassword}
          onRepeat={setRepeat}
          autoFocus
        />
        <p className="mb-3 text-center text-sm text-yellow">
          Nobody can reset it. If you forget it, your data is gone.
        </p>
        <Button type="submit" variant="primary" busy={create.busy} disabled={!acceptable}>
          Create vault
        </Button>
      </form>
    </GateFrame>
  );
}

function RecoveryKit({ password, onDone }: { password: string; onDone: () => void }) {
  const [saved, setSaved] = useState<string | null>(null);
  const pick = useCommand("pick_kit_path");
  // The agent asks for the password again when the vault was made more than 10 minutes ago.
  const needsPassword = useRef(false);
  const save = useCommand("save_recovery_kit", {
    onError: (error) => {
      needsPassword.current = error.code === "needs_password" || error.code === "needs_proof";
      return needsPassword.current;
    },
  });

  const saveKit = async () => {
    const path = await pick.run({});
    if (!path) return;

    needsPassword.current = false;
    let done = await save.run({ path, password: null });
    if (!done && needsPassword.current) done = await save.run({ path, password });
    if (done) setSaved(path);
  };

  return (
    <GateFrame title="Save your recovery kit" top={<Progress step="kit" />}>
      <p className="text-center text-soft">Print it and keep it away from this computer.</p>
      <p className="mb-4 text-center text-soft">
        Without it and your master password, your data is gone.
      </p>
      <p
        className="mb-3 line-clamp-2 min-h-8 text-center text-xs break-all text-muted"
        title={saved ?? undefined}
      >
        {saved && `Saved to ${visibleText(saved)}`}
      </p>
      {saved ? (
        <Button variant="primary" autoFocus onClick={onDone}>
          Continue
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
      <Button
        variant="ghost"
        size="sm"
        className={`mt-2 self-center text-muted! ${saved ? "invisible" : ""}`}
        onClick={onDone}
      >
        I'll do it later
      </Button>
    </GateFrame>
  );
}

function QuickPin({ password, onDone }: { password: string; onDone: () => void }) {
  const [pin, setPin] = useState("");
  const form = useFormError();
  const set = useCommand("set_pin", { onDone, onError: form.onError });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (pin.length >= 4) void set.run({ password, pin });
  };

  return (
    <GateFrame title="Add a PIN" top={<Progress step="pin" />}>
      <p className="mb-4 text-center text-soft">
        A quick unlock for the day, after your master password.
      </p>
      <form onSubmit={submit} className="flex flex-col">
        <Field label="PIN" error={form.error}>
          <PasswordInput
            autoFocus
            inputMode="numeric"
            value={pin}
            onChange={(event) => {
              setPin(event.target.value);
              form.clear();
            }}
          />
        </Field>
        <Button type="submit" variant="primary" busy={set.busy} disabled={pin.length < 4}>
          Set PIN
        </Button>
      </form>
      <Button variant="ghost" size="sm" className="mt-2 self-center text-muted!" onClick={onDone}>
        Skip
      </Button>
    </GateFrame>
  );
}

function Finish() {
  const navigate = useNavigate();

  const addProject = async () => {
    await navigate({ to: "/" });
    openDialog("new-project");
  };

  return (
    <GateFrame title="Bring your secrets" top={<Progress step="import" />}>
      <Button icon="upload" onClick={() => void navigate({ to: "/settings/transfer" })}>
        Import from 1Password or CSV
      </Button>
      <Button icon="env" className="mt-2.5" onClick={() => void addProject()}>
        Add an env project
      </Button>
      <Button
        variant="primary"
        autoFocus
        className="mt-6"
        onClick={() => void navigate({ to: "/" })}
      >
        Open vault
      </Button>
    </GateFrame>
  );
}

function Flow() {
  const [step, setStep] = useState<Step>("welcome");
  // Held only until the PIN step is over, because setting a PIN needs it.
  const password = useRef("");

  const leavePin = () => {
    password.current = "";
    setStep("import");
  };

  if (step === "welcome") return <Welcome onStart={() => setStep("password")} />;
  if (step === "password") {
    return (
      <MasterPassword
        onCreated={(chosen) => {
          password.current = chosen;
          setStep("kit");
        }}
      />
    );
  }
  if (step === "kit") {
    return <RecoveryKit password={password.current} onDone={() => setStep("pin")} />;
  }
  if (step === "pin") return <QuickPin password={password.current} onDone={leavePin} />;

  return <Finish />;
}

/** The first run. Only a start without a vault gets it; anyone else goes home. */
export function Onboarding() {
  const { vault } = useStatus();
  const [firstRun] = useState(vault === "missing");

  return firstRun ? <Flow /> : <Navigate to="/" replace />;
}
