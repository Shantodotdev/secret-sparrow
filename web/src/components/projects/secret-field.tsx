import { useState, type KeyboardEvent } from "react";
import { useCommand } from "../../lib/use-command";
import { Button } from "../button";
import { Field } from "../field";
import { Textarea } from "../textarea";

const GENERATED = {
  characters: {
    length: 32,
    lowercase: true,
    uppercase: true,
    digits: true,
    symbols: false,
    avoid_ambiguous: false,
  },
};

type SecretFieldProps = {
  label: string;
  value: string;
  onChange: (value: string) => void;
  error?: string | null;
  autofocus?: boolean;
};

/**
 * A new secret of one or more lines, hidden unless asked. Enter adds a line and Ctrl+Enter sends
 * the form. The owner holds the value and clears it.
 */
export function SecretField({ label, value, onChange, error, autofocus }: SecretFieldProps) {
  const [shown, setShown] = useState(false);
  const generate = useCommand("generate");

  const make = async () => {
    const made = await generate.run(GENERATED);
    if (made) onChange(made.value);
  };
  const submit = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
    event.preventDefault();
    event.currentTarget.form?.requestSubmit();
  };

  return (
    <Field
      label={label}
      error={error}
      aside={
        <span className="-my-1.5 flex gap-1">
          <Button
            variant="ghost"
            size="sm"
            icon={shown ? "eye-off" : "eye"}
            aria-pressed={shown}
            onClick={() => setShown(!shown)}
          >
            {shown ? "Hide" : "Show"}
          </Button>
          <Button variant="ghost" size="sm" icon="wand" busy={generate.busy} onClick={make}>
            Generate
          </Button>
        </span>
      }
    >
      <Textarea
        mono
        rows={3}
        value={value}
        data-autofocus={autofocus || undefined}
        autoComplete="off"
        autoCapitalize="off"
        autoCorrect="off"
        data-1p-ignore
        data-lpignore="true"
        className={shown ? "" : "[&_textarea]:[-webkit-text-security:disc]"}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={submit}
      />
    </Field>
  );
}
