import type { ReactNode } from "react";

type PageHeaderProps = {
  title: string;
  /** Buttons at the right. */
  actions?: ReactNode;
  /** Something small beside the title, such as a badge. */
  badge?: ReactNode;
};

export function PageHeader({ title, actions, badge }: PageHeaderProps) {
  return (
    <header className="flex min-h-10 shrink-0 flex-wrap items-center gap-x-4 gap-y-2">
      <div className="flex min-w-0 flex-1 basis-60 items-center gap-3">
        {/* Focusable from code, for when the control that had focus is gone. */}
        <h1 tabIndex={-1} className="truncate" title={title}>
          {title}
        </h1>
        {badge}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </header>
  );
}
