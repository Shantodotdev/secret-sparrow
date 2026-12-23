import { useEffect, useState } from "react";
import { api, type Strength } from "../../lib/api";
import { Field } from "../field";
import { PasswordInput } from "../input";
import { StrengthMeter } from "../strength-meter";

export const MIN_PASSWORD_LENGTH = 10;

/** How strong a password is, asked from the agent shortly after typing stops. */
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
    }, 200);

    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [password]);

  return strength;
}

/** Whether a new password is long enough and typed the same twice. */
export function isAcceptable(password: string, repeat: string): boolean {
  return [...password].length >= MIN_PASSWORD_LENGTH && password === repeat;
}

type NewPasswordFieldsProps = {
  /** What is being chosen, such as "Master password". */
  label: string;
  password: string;
  repeat: string;
  onPassword: (value: string) => void;
  onRepeat: (value: string) => void;
  autoFocus?: boolean;
};

/** A new password typed twice, with its strength and the time it takes to guess. */
export function NewPasswordFields(props: NewPasswordFieldsProps) {
  const { label, password, repeat, onPassword, onRepeat, autoFocus } = props;
  const strength = useStrength(password);
  const short = password !== "" && [...password].length < MIN_PASSWORD_LENGTH;
  const differ = repeat !== "" && !password.startsWith(repeat) && repeat !== password;

  return (
    <>
      <Field
        label={label}
        aside={
          <span className={`text-xs ${short ? "text-yellow" : "text-muted"}`}>
            At least {MIN_PASSWORD_LENGTH} characters
          </span>
        }
      >
        <PasswordInput
          autoFocus={autoFocus}
          data-autofocus={autoFocus || undefined}
          value={password}
          onChange={(event) => onPassword(event.target.value)}
        />
      </Field>
      <div className="-mt-3 mb-2">
        <StrengthMeter score={strength?.score ?? null} />
        <p className="h-4 truncate text-xs text-muted" title={strength?.advice ?? undefined}>
          {strength && `Time to guess: ${strength.crack_time}`}
        </p>
      </div>
      <Field label="Repeat it" error={differ ? "The two do not match." : null}>
        <PasswordInput value={repeat} onChange={(event) => onRepeat(event.target.value)} />
      </Field>
    </>
  );
}
