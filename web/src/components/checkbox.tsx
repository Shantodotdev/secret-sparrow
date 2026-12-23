import type { ReactNode } from "react";
import { Icon } from "./icon";

type CheckboxProps = {
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** Shown beside the box. Without it, give `aria-label`. */
  children?: ReactNode;
  "aria-label"?: string;
  disabled?: boolean;
};

export function Checkbox({ checked, onChange, children, disabled, ...rest }: CheckboxProps) {
  return (
    <label className="inline-flex min-w-0 cursor-pointer items-center gap-2.5 has-disabled:cursor-default has-disabled:opacity-50">
      <span className="relative grid size-4.5 shrink-0 place-items-center">
        <input
          type="checkbox"
          checked={checked}
          disabled={disabled}
          aria-label={rest["aria-label"]}
          onChange={(event) => onChange(event.target.checked)}
          className="peer size-4.5 cursor-pointer appearance-none rounded-xs border border-line-hover bg-field checked:border-primary checked:bg-primary focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
        />
        <Icon
          name="check"
          size={13}
          className="pointer-events-none absolute text-on-primary opacity-0 peer-checked:opacity-100"
        />
      </span>
      {children && <span className="min-w-0">{children}</span>}
    </label>
  );
}
