import { useEffect } from "react";
import { useNow } from "../lib/hooks";
import { modalStack } from "../lib/modal-stack";
import { toast, toastStore, type Toast } from "../lib/toast";
import { Icon } from "./icon";

const ERROR_MS = 8000;

function ToastItem({ entry }: { entry: Toast }) {
  const now = useNow(1000);
  const lasts = entry.kind === "copied" ? entry.clearsAt - entry.from : ERROR_MS;
  const left = entry.kind === "copied" ? Math.max(0, Math.ceil((entry.clearsAt - now) / 1000)) : 0;

  useEffect(() => {
    const timer = window.setTimeout(() => toast.dismiss(entry.id), lasts);
    return () => window.clearTimeout(timer);
  }, [entry.id, lasts]);

  return (
    <div className="pointer-events-auto relative flex w-80 max-w-full animate-pop-in items-start gap-2.5 overflow-hidden floating py-3 pr-2 pl-3.5">
      <Icon
        name={entry.kind === "error" ? "alert-circle" : "check-circle"}
        className={`mt-0.5 ${entry.kind === "error" ? "text-red" : "text-green"}`}
      />
      <p className="min-w-0 flex-1 break-words">
        {entry.kind === "error" ? (
          entry.message
        ) : (
          <>
            Copied, clears in <span className="tabular-nums">{left} s</span>
          </>
        )}
      </p>
      <button
        type="button"
        aria-label="Dismiss"
        className="grid size-6 shrink-0 place-items-center rounded-sm text-muted hover:bg-hover hover:text-ink"
        onClick={() => toast.dismiss(entry.id)}
      >
        <Icon name="close" size={14} />
      </button>
      {entry.kind === "copied" && (
        <span
          aria-hidden
          style={{ animationDuration: `${lasts}ms` }}
          className="absolute inset-x-0 bottom-0 h-0.5 origin-left animate-drain bg-line-hover"
        />
      )}
    </div>
  );
}

/** Where toasts appear. Render it once, at the root. */
export function Toasts() {
  const entries = toastStore.use();
  // Dialogs and drawers have their buttons at the bottom, so toasts move out of the way.
  const covering = modalStack.use().length > 0;

  return (
    <div
      role="status"
      aria-live="polite"
      className={`pointer-events-none fixed right-4 z-30 flex max-w-[calc(100vw-32px)] flex-col items-end gap-2 ${covering ? "top-4" : "bottom-4"}`}
    >
      {entries.map((entry) => (
        <ToastItem key={entry.id} entry={entry} />
      ))}
    </div>
  );
}
