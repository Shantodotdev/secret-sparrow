import type { ButtonHTMLAttributes, ReactNode, Ref } from "react";
import { Icon, type IconName } from "./icon";
import { Spinner } from "./spinner";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "sm" | "md";

const VARIANTS: Record<ButtonVariant, string> = {
  primary: "border-transparent bg-primary text-on-primary hover:bg-primary-hover",
  secondary: "border-line-strong bg-panel text-ink hover:border-line-hover hover:bg-hover",
  ghost: "border-transparent text-soft hover:bg-hover hover:text-ink",
  danger: "border-transparent bg-red-solid text-on-primary hover:bg-red-hover",
};

/** The look of a button, for a link that should look like one. */
export function buttonClass(
  variant: ButtonVariant = "secondary",
  size: ButtonSize = "md",
  iconOnly = false,
): string {
  const shape =
    size === "sm"
      ? `h-control-sm gap-1.5 text-sm ${iconOnly ? "w-control-sm" : "px-3"}`
      : `h-control gap-2 ${iconOnly ? "w-control" : "px-4"}`;

  return `relative inline-flex shrink-0 items-center justify-center rounded-full border font-medium whitespace-nowrap transition-colors disabled:opacity-50 aria-busy:cursor-progress ${shape} ${VARIANTS[variant]}`;
}

type Common = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "aria-label"> & {
  variant?: ButtonVariant;
  size?: ButtonSize;
  icon?: IconName;
  iconClassName?: string;
  /** Shows a spinner over the content. The button keeps its width and ignores clicks. */
  busy?: boolean;
  ref?: Ref<HTMLButtonElement>;
};

export type ButtonProps = Common &
  (
    | { iconOnly?: false; label?: string; children: ReactNode }
    | { iconOnly: true; label: string; icon: IconName; children?: never }
  );

export function Button({
  variant = "secondary",
  size = "md",
  icon,
  iconClassName,
  iconOnly = false,
  busy = false,
  label,
  className = "",
  children,
  onClick,
  type = "button",
  ...rest
}: ButtonProps) {
  return (
    <button
      {...rest}
      type={type}
      aria-label={label}
      aria-busy={busy || undefined}
      title={rest.title ?? (iconOnly ? label : undefined)}
      className={`${buttonClass(variant, size, iconOnly)} ${className}`}
      // A busy button stays focusable, so focus is not lost while it works.
      onClick={(event) => (busy ? event.preventDefault() : onClick?.(event))}
    >
      <span className={`contents ${busy ? "*:invisible" : ""}`}>
        {icon && <Icon name={icon} size={size === "sm" ? 14 : 16} className={iconClassName} />}
        {!iconOnly && <span>{children}</span>}
      </span>
      {busy && (
        <span className="absolute inset-0 flex items-center justify-center">
          <Spinner size={size === "sm" ? 14 : 16} />
        </span>
      )}
    </button>
  );
}
