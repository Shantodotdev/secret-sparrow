import { useState, type InputHTMLAttributes, type ReactNode, type Ref } from "react";
import { useFieldProps } from "./field";
import { Icon, type IconName } from "./icon";

export type InputProps = InputHTMLAttributes<HTMLInputElement> & {
  icon?: IconName;
  /** Something inside the box after the text, such as a button. */
  trailing?: ReactNode;
  mono?: boolean;
  ref?: Ref<HTMLInputElement>;
};

/** A one-line text field. */
export function Input({ icon, trailing, mono, className = "", id, ...rest }: InputProps) {
  const field = useFieldProps(id);

  return (
    <div className={`field-box h-control px-3 ${className}`}>
      {icon && <Icon name={icon} className="text-muted" />}
      <input
        type="text"
        autoComplete="off"
        spellCheck={false}
        {...rest}
        {...field}
        className={`h-full w-full ${mono ? "font-mono text-sm" : ""}`}
      />
      {trailing}
    </div>
  );
}

/** A secret being typed: hidden unless asked, never filled in or checked for spelling. */
export function PasswordInput(props: Omit<InputProps, "type" | "trailing">) {
  const [shown, setShown] = useState(false);

  return (
    <Input
      {...props}
      type={shown ? "text" : "password"}
      autoComplete="off"
      autoCapitalize="off"
      autoCorrect="off"
      spellCheck={false}
      data-1p-ignore
      data-lpignore="true"
      trailing={
        <button
          type="button"
          aria-label={shown ? "Hide password" : "Show password"}
          aria-pressed={shown}
          className="-mr-1.5 grid size-7 shrink-0 place-items-center rounded-sm text-muted hover:bg-hover hover:text-ink"
          onClick={() => setShown(!shown)}
        >
          <Icon name={shown ? "eye-off" : "eye"} />
        </button>
      }
    />
  );
}
