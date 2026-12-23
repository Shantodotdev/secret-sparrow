import { useStatus } from "../../lib/agent-state";
import type { Proof } from "../../lib/api";
import { Button } from "../button";
import { Field } from "../field";
import { PasswordInput } from "../input";

export type Way = "pin" | "password" | "security_key";

/** The proof that goes with an answer, or null while nothing usable is typed. */
export function toProof(way: Way, secret: string): Proof | null {
  if (way === "security_key") return { security_key: secret || null };
  if (!secret) return null;

  return way === "pin" ? { pin: secret } : { password: secret };
}

const LABELS: Record<Way, string> = {
  pin: "PIN",
  password: "Master password",
  security_key: "Security key PIN, if it has one",
};

type ProofFieldProps = {
  way: Way;
  onWay: (way: Way) => void;
  secret: string;
  onSecret: (secret: string) => void;
  error: string | null;
};

/** Asks who is at the keyboard before a protected stage is allowed. */
export function ProofField({ way, onWay, secret, onSecret, error }: ProofFieldProps) {
  const status = useStatus();
  const ways: [Way, string, boolean][] = [
    ["pin", "Use PIN", status.pin_ready],
    ["password", "Use password", true],
    ["security_key", "Use security key", status.security_key_ready],
  ];

  return (
    <Field
      label={LABELS[way]}
      error={error}
      aside={
        <span className="flex gap-1">
          {ways.map(
            ([other, label, usable]) =>
              usable &&
              other !== way && (
                <Button key={other} variant="ghost" size="sm" onClick={() => onWay(other)}>
                  {label}
                </Button>
              ),
          )}
        </span>
      }
    >
      <PasswordInput
        // A new field for each way, so a typed PIN is not sent as a password.
        key={way}
        value={secret}
        inputMode={way === "pin" ? "numeric" : undefined}
        onChange={(event) => onSecret(event.target.value)}
        // Enter never allows: that takes a button.
        onKeyDown={(event) => event.key === "Enter" && event.preventDefault()}
      />
    </Field>
  );
}

/** The way offered first: the PIN while it works. */
export function firstWay(pinReady: boolean): Way {
  return pinReady ? "pin" : "password";
}
