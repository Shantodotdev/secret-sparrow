import { visibleText } from "../../lib/untrusted";
import { useScrolls } from "./use-scrolls";

type KeyChipsProps = { names: string[]; fresh?: string[] };

/**
 * Every key name, wrapped, in a box that scrolls and says so when there are many. Keys an earlier
 * rule does not have come first, so none of them can be out of view.
 */
export function KeyChips({ names, fresh = [] }: KeyChipsProps) {
  const added = new Set(fresh);
  const sorted = names.toSorted((a, b) => Number(added.has(b)) - Number(added.has(a)));
  const { box, scrolls } = useScrolls<HTMLUListElement>(names.join());

  return (
    <div className="min-w-0">
      <ul
        ref={box}
        tabIndex={scrolls ? 0 : undefined}
        className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto"
      >
        {sorted.map((name, index) => (
          <li
            key={`${index} ${name}`}
            className={`max-w-full rounded-sm border px-1.5 py-0.5 font-mono text-xs wrap-anywhere ${added.has(name) ? "border-yellow bg-yellow-tint" : "border-line-strong bg-raised"}`}
          >
            {visibleText(name)}
            {added.has(name) && (
              <span className="ml-1.5 font-sans font-medium text-yellow">new</span>
            )}
          </li>
        ))}
      </ul>
      {scrolls && <p className="mt-1 text-xs text-yellow">Scroll to see all {names.length} keys</p>}
    </div>
  );
}
