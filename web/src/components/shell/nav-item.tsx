import { Link, type LinkProps } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { Icon, type IconName } from "../icon";
import { Tooltip } from "../tooltip";

type NavItemProps = {
  label: string;
  icon: IconName;
  color: string;
  /** Shows only the icon, with the label as a tooltip. */
  rail: boolean;
  active?: boolean;
  badge?: number;
  /** Where it goes. Without it, `onClick` makes it a button. */
  link?: Pick<LinkProps, "to" | "params">;
  onClick?: () => void;
  /** Quiet text at the right, such as a shortcut. */
  hint?: string;
  indent?: boolean;
};

/** One 34px sidebar row. */
export function NavItem({
  label,
  icon,
  color,
  rail,
  active,
  badge,
  link,
  onClick,
  hint,
  indent,
}: NavItemProps) {
  const className = `relative flex h-nav w-full min-w-0 shrink-0 items-center gap-3 rounded-md text-left -outline-offset-2! transition-colors ${rail ? "justify-center" : indent ? "pr-3 pl-8" : "px-3"} ${active ? "bg-selected text-ink" : "text-soft hover:bg-hover hover:text-ink"}`;
  const name = badge ? `${label}, ${badge} waiting` : label;

  const content: ReactNode = (
    <>
      <Icon name={icon} size={rail ? 18 : 16} className={color} />
      {!rail && <span className="min-w-0 flex-1 truncate">{label}</span>}
      {!rail && hint && <span className="text-xs text-muted">{hint}</span>}
      {!rail && badge ? (
        <span className="min-w-5 rounded-full bg-selected px-1.5 text-center text-xs font-medium text-ink tabular-nums">
          {badge}
        </span>
      ) : null}
      {rail && badge ? (
        <span className="absolute top-1.5 right-2 size-2 rounded-full bg-yellow" />
      ) : null}
    </>
  );

  const control = link ? (
    // The route's section decides what is highlighted, not the link's own idea of "active".
    <Link
      {...link}
      activeProps={{}}
      aria-label={name}
      aria-current={active ? "page" : undefined}
      className={className}
    >
      {content}
    </Link>
  ) : (
    <button type="button" aria-label={name} className={className} onClick={onClick}>
      {content}
    </button>
  );

  return rail ? (
    <Tooltip text={name} placement="right" className="w-full shrink-0">
      {control}
    </Tooltip>
  ) : (
    control
  );
}
