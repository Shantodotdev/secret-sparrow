import { Link, type LinkProps } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { Icon } from "./icon";

type ListRowProps = {
  /** An icon or checkbox at the start. */
  leading?: ReactNode;
  title: ReactNode;
  /** Quieter text after the title. */
  detail?: ReactNode;
  /** Right-aligned facts, such as a date. */
  meta?: ReactNode;
  /** Buttons at the end. They sit above the row's own target. */
  actions?: ReactNode;
  selected?: boolean;
  /** Where the row goes. Without it, `onClick` makes it a button. */
  link?: Pick<LinkProps, "to" | "params" | "search" | "replace">;
  onClick?: () => void;
  /** Accessible name of the row's target. */
  label: string;
};

/**
 * One 45px row. Put rows in a container with `onKeyDown={moveBetweenRows}` to move through them
 * with the arrow keys.
 */
export function ListRow({
  leading,
  title,
  detail,
  meta,
  actions,
  selected,
  link,
  onClick,
  label,
}: ListRowProps) {
  const target = "absolute inset-0 rounded-md -outline-offset-2!";

  return (
    <div
      className={`group relative flex h-row items-center gap-3 rounded-md px-3 transition-colors ${selected ? "bg-selected" : "hover:bg-hover"}`}
    >
      {link ? (
        <Link
          {...link}
          data-row
          aria-label={label}
          aria-current={selected || undefined}
          className={target}
        />
      ) : (
        <button
          type="button"
          data-row
          aria-label={label}
          aria-current={selected || undefined}
          className={target}
          onClick={onClick}
        />
      )}
      {leading && (
        <span className="pointer-events-none relative flex shrink-0 *:pointer-events-auto">
          {leading}
        </span>
      )}
      <span className="pointer-events-none relative flex min-w-0 flex-1 items-baseline gap-2.5">
        <span className="min-w-0 truncate">{title}</span>
        {detail && <span className="min-w-0 flex-1 truncate text-sm text-muted">{detail}</span>}
      </span>
      {meta && (
        <span className="pointer-events-none relative flex shrink-0 items-center gap-3 text-sm text-muted *:pointer-events-auto">
          {meta}
        </span>
      )}
      {actions && <span className="relative flex shrink-0 items-center gap-0.5">{actions}</span>}
    </div>
  );
}

type GroupHeaderProps = {
  label: string;
  count?: number;
  icon?: ReactNode;
  collapsed: boolean;
  onToggle: () => void;
};

/** The bar above a group of rows. */
export function ListGroupHeader({ label, count, icon, collapsed, onToggle }: GroupHeaderProps) {
  return (
    <button
      type="button"
      data-row
      aria-expanded={!collapsed}
      onClick={onToggle}
      className="flex h-10 w-full items-center gap-2.5 rounded-md bg-raised px-3 text-left font-semibold -outline-offset-2! hover:bg-selected"
    >
      <Icon name={collapsed ? "chevron-right" : "chevron-down"} className="text-muted" />
      {icon}
      <span className="min-w-0 truncate">{label}</span>
      {count !== undefined && (
        <span className="text-xs font-medium text-muted tabular-nums">{count}</span>
      )}
    </button>
  );
}
