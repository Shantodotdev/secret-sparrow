import { useId, type ReactNode } from "react";

type PanelProps = {
  title?: string;
  /** A link or button at the right of the title. */
  action?: ReactNode;
  /** No padding around the content, for rows that reach the edges. */
  flush?: boolean;
  children: ReactNode;
  className?: string;
};

/** A titled card. It fills the height it is given and scrolls its own content. */
export function Panel({ title, action, flush, children, className = "" }: PanelProps) {
  const id = useId();

  return (
    <section
      aria-labelledby={title ? id : undefined}
      className={`flex min-h-0 min-w-0 flex-col panel ${className}`}
    >
      {title && (
        <header className="flex shrink-0 items-center justify-between gap-3 px-4.5 pt-4 pb-3">
          <h2 id={id} className="min-w-0 truncate">
            {title}
          </h2>
          {action}
        </header>
      )}
      <div
        className={`min-h-0 flex-1 overflow-y-auto ${flush ? "pb-2" : `px-4.5 pb-4.5 ${title ? "" : "pt-4.5"}`}`}
      >
        {children}
      </div>
    </section>
  );
}
