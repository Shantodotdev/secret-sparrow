import type { ReactNode } from "react";
import { Icon, type IconName } from "./icon";

type EmptyStateProps = {
  icon: IconName;
  title: string;
  /** One button or link. */
  action?: ReactNode;
  className?: string;
};

export function EmptyState({ icon, title, action, className = "" }: EmptyStateProps) {
  return (
    <div
      className={`flex h-full min-h-40 flex-col items-center justify-center gap-3 p-6 text-center ${className}`}
    >
      <span className="grid size-11 place-items-center rounded-full border border-line bg-raised text-muted">
        <Icon name={icon} size={20} />
      </span>
      <p className="font-medium text-soft">{title}</p>
      {action}
    </div>
  );
}
