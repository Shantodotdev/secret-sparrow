import { createContext, use, useId, type ReactNode } from "react";

type FieldContext = { id: string; errorId: string; invalid: boolean };

const Context = createContext<FieldContext | null>(null);

/** The attributes a control inside a {@link Field} needs to be labelled and to show its error. */
export function useFieldProps(id?: string) {
  const field = use(Context);

  return {
    id: id ?? field?.id,
    "aria-invalid": field?.invalid || undefined,
    "aria-describedby": field?.invalid ? field.errorId : undefined,
  };
}

type FieldProps = {
  label: string;
  error?: string | null;
  /** Keeps the label for screen readers only. */
  hideLabel?: boolean;
  /** Something beside the label, such as a small link. */
  aside?: ReactNode;
  children: ReactNode;
  className?: string;
};

/** A label, its control and room for an error, so showing the error moves nothing. */
export function Field({ label, error, hideLabel, aside, children, className = "" }: FieldProps) {
  const id = useId();
  const errorId = `${id}-error`;

  return (
    <div className={`min-w-0 ${className}`}>
      <div className={hideLabel ? "sr-only" : "mb-1.5 flex items-baseline justify-between gap-2"}>
        <label htmlFor={id} className="text-sm font-medium text-soft">
          {label}
        </label>
        {aside}
      </div>
      <Context value={{ id, errorId, invalid: Boolean(error) }}>{children}</Context>
      <p id={errorId} role="alert" className="mt-1 min-h-4 pb-1.5 text-xs text-red">
        {error}
      </p>
    </div>
  );
}
