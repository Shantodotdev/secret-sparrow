import { useScrolls } from "./use-scrolls";

type ScrollBoxProps = { label: string; text: string; className?: string };

/**
 * A whole command or path in a box that scrolls. Nothing is cut: when it does not fit, the box
 * says how long it is. `text` must already have its hidden characters written out.
 */
export function ScrollBox({ label, text, className = "max-h-28" }: ScrollBoxProps) {
  const { box, scrolls } = useScrolls<HTMLPreElement>(text);

  return (
    <div className="min-w-0">
      <pre
        ref={box}
        aria-label={label}
        // Reachable by keyboard only when there is something to scroll to.
        tabIndex={scrolls ? 0 : undefined}
        className={`overflow-y-auto rounded-md border border-line-strong bg-field px-3 py-2 font-mono text-sm wrap-anywhere whitespace-break-spaces ${className}`}
      >
        {text}
      </pre>
      {scrolls && (
        <p className="mt-1 text-xs text-yellow">
          Scroll to see all {text.length.toLocaleString("en-US")} characters
        </p>
      )}
    </div>
  );
}
