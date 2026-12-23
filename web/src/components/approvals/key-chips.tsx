import { visibleText } from "../../lib/untrusted";

type KeyChipsProps = { names: string[]; fresh?: string[] };

/** Every key name, wrapped, in a box that scrolls when there are many. */
export function KeyChips({ names, fresh = [] }: KeyChipsProps) {
  const added = new Set(fresh);

  return (
    <ul
      tabIndex={names.length > 12 ? 0 : undefined}
      className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto"
    >
      {names.map((name, index) => (
        <li
          key={`${index} ${name}`}
          className={`max-w-full rounded-sm border px-1.5 py-0.5 font-mono text-xs wrap-anywhere ${added.has(name) ? "border-yellow bg-yellow-tint" : "border-line-strong bg-raised"}`}
        >
          {visibleText(name)}
          {added.has(name) && <span className="ml-1.5 font-sans font-medium text-yellow">new</span>}
        </li>
      ))}
    </ul>
  );
}
