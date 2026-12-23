import type { KeyboardEvent } from "react";
import { wrapIndex } from "../lib/focus";
import { Icon, type IconName } from "./icon";

type SegmentedProps<Value extends string> = {
  label: string;
  value: Value;
  options: { value: Value; label: string; icon?: IconName }[];
  onChange: (value: Value) => void;
};

/** A choice between a few views or modes, all visible. Arrow keys move the choice. */
export function Segmented<Value extends string>({
  label,
  value,
  options,
  onChange,
}: SegmentedProps<Value>) {
  const move = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();

    const current = options.findIndex((option) => option.value === value);
    const next = wrapIndex(current, step, options.length);
    onChange(options[next]!.value);
    event.currentTarget.querySelectorAll("button")[next]?.focus();
  };

  return (
    <div
      role="radiogroup"
      aria-label={label}
      onKeyDown={move}
      className="inline-flex h-control shrink-0 items-center gap-0.5 rounded-full border border-line bg-panel p-0.5"
    >
      {options.map((option) => {
        const selected = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={selected}
            tabIndex={selected ? 0 : -1}
            onClick={() => onChange(option.value)}
            className={`inline-flex h-full items-center gap-1.5 rounded-full px-3.5 text-sm font-medium whitespace-nowrap transition-colors ${selected ? "bg-selected text-ink" : "text-muted hover:text-ink"}`}
          >
            {option.icon && <Icon name={option.icon} size={14} />}
            {option.label}
          </button>
        );
      })}
    </div>
  );
}
