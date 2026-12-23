import { useEffect, useRef, useState } from "react";
import { api } from "../../lib/api";
import { Button } from "../button";
import { Field } from "../field";
import { GeneratorButton } from "../generator/generator-popover";
import { Input, PasswordInput } from "../input";
import { RevealValue } from "../reveal-value";
import { Select } from "../select";
import { StrengthMeter } from "../strength-meter";
import { Textarea } from "../textarea";
import type { DraftField } from "./form-model";
import { inSentence, isSecretKind, TEMPLATES } from "./kinds";

const HINTS = new Map(
  Object.values(TEMPLATES)
    .flat()
    .map((entry) => [entry.id, entry.hint]),
);

const CUSTOM_KINDS = [
  { value: "text" as const, label: "Text" },
  { value: "password" as const, label: "Password" },
  { value: "url" as const, label: "Website" },
  { value: "date" as const, label: "Date" },
];

// The core's limit is in bytes; this keeps a form well under it.
const MAX_LENGTH = 65_536;

type FormFieldProps = {
  item: string | null;
  field: DraftField;
  error: string | null;
  onChange: (field: DraftField) => void;
  onRemove?: () => void;
};

/** One field of the form. A stored secret stays masked until the user chooses to change it. */
export function FormField({ item, field, error, onChange, onRemove }: FormFieldProps) {
  const label = field.label || "field";
  const name = inSentence(label);
  const remove = onRemove && (
    <Button variant="ghost" iconOnly icon="trash" label={`Remove ${name}`} onClick={onRemove} />
  );
  const control =
    field.value === null && item !== null ? (
      <Unchanged item={item} field={field} onChange={(value) => onChange({ ...field, value })} />
    ) : (
      <Editor field={field} onChange={(value) => onChange({ ...field, value })} />
    );
  const revert = field.stored && field.value !== null && (
    <button
      type="button"
      className="rounded-xs text-xs text-link hover:underline"
      onClick={() => onChange({ ...field, value: null })}
    >
      Keep current
    </button>
  );

  if (!field.custom) {
    return (
      <Field label={field.label} aside={revert}>
        <div className="flex items-start gap-2">
          <div className="min-w-0 flex-1">{control}</div>
          {remove}
        </div>
      </Field>
    );
  }

  return (
    <fieldset className="min-w-0">
      <legend className="sr-only">Custom field</legend>
      <div className="flex items-start gap-2">
        <Field label="Field name" hideLabel error={error} className="-mb-4 flex-1">
          <Input
            placeholder="Field name"
            maxLength={100}
            value={field.label}
            onChange={(event) => onChange({ ...field, label: event.target.value })}
          />
        </Field>
        <Select
          label="Field type"
          className="w-36! shrink-0"
          value={field.kind as (typeof CUSTOM_KINDS)[number]["value"]}
          placeholder="Hidden"
          disabled={field.existing}
          options={CUSTOM_KINDS}
          // A typed value moves along; a date typed as text is still the same text.
          onChange={(kind) => onChange({ ...field, kind })}
        />
        {remove}
      </div>
      <div className="mt-2">
        <Field label={label} hideLabel>
          {control}
        </Field>
      </div>
      {revert && <div className="-mt-3 mb-3 flex justify-end">{revert}</div>}
    </fieldset>
  );
}

function Unchanged({
  item,
  field,
  onChange,
}: {
  item: string;
  field: DraftField;
  /** An empty text starts typing a new value. */
  onChange: (value: string) => void;
}) {
  const name = inSentence(field.label);

  return (
    <div className="flex gap-2">
      <div className="flex min-h-control min-w-0 flex-1 items-center gap-2 rounded-md border border-line bg-raised py-0.5 pr-0.5 pl-3">
        <div className="min-w-0 flex-1">
          <RevealValue
            label={name}
            multiline={field.kind === "note"}
            reveal={async () =>
              (await api.call("reveal_field", { id: item, field: field.id })).value
            }
          />
        </div>
        <Button size="sm" aria-label={`Change ${name}`} onClick={() => onChange("")}>
          Change
        </Button>
      </div>
      {field.kind === "password" && <GeneratorButton onUse={onChange} />}
    </div>
  );
}

function Editor({ field, onChange }: { field: DraftField; onChange: (value: string) => void }) {
  const value = field.value ?? "";
  // Focus moves into a stored secret that the user just chose to change.
  const autoFocus = field.stored;
  const shared = {
    autoFocus,
    maxLength: MAX_LENGTH,
    value,
    placeholder: HINTS.get(field.id),
  };

  if (field.kind === "note") {
    return <Textarea {...shared} rows={4} onChange={(event) => onChange(event.target.value)} />;
  }
  if (field.kind === "password") {
    return <NewPassword field={field} value={value} onChange={onChange} />;
  }

  const Component = isSecretKind(field.kind) ? PasswordInput : Input;
  return (
    <Component
      {...shared}
      mono={field.kind !== "text"}
      onChange={(event) => onChange(event.target.value)}
    />
  );
}

/** How strong the typed password is. The value is only sent to the agent's estimate. */
function useStrength(password: string): number | null {
  const [score, setScore] = useState<number | null>(null);
  const latest = useRef(0);

  useEffect(() => {
    const request = ++latest.current;
    if (password === "") return setScore(null);
    const timer = window.setTimeout(async () => {
      try {
        const strength = await api.call("strength", { password });
        if (request === latest.current) setScore(strength.score);
      } catch {
        // The meter is a hint. Saving reports anything that is wrong.
        if (request === latest.current) setScore(null);
      }
    }, 150);
    return () => window.clearTimeout(timer);
  }, [password]);

  return password === "" ? null : score;
}

function NewPassword({
  field,
  value,
  onChange,
}: {
  field: DraftField;
  value: string;
  onChange: (value: string) => void;
}) {
  const score = useStrength(value);

  return (
    <>
      <div className="flex gap-2">
        <div className="min-w-0 flex-1">
          <PasswordInput
            mono
            autoFocus={field.stored}
            maxLength={MAX_LENGTH}
            value={value}
            onChange={(event) => onChange(event.target.value)}
          />
        </div>
        <GeneratorButton onUse={onChange} />
      </div>
      <div className="mt-1.5">
        <StrengthMeter score={score} />
      </div>
    </>
  );
}
