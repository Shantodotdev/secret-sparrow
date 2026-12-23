import { useRef, type KeyboardEvent } from "react";
import { useShortcut } from "../lib/shortcut-registry";
import { Icon } from "./icon";
import { Kbd } from "./kbd";

type SearchInputProps = {
  value: string;
  onChange: (value: string) => void;
  label: string;
  placeholder?: string;
  className?: string;
  onKeyDown?: (event: KeyboardEvent<HTMLInputElement>) => void;
};

/** The search pill of a list. `/` moves to it and Esc clears it. */
export function SearchInput({
  value,
  onChange,
  label,
  placeholder = label,
  className = "",
  onKeyDown,
}: SearchInputProps) {
  const input = useRef<HTMLInputElement>(null);
  useShortcut({
    keys: "/",
    label: "Search this list",
    group: "This screen",
    run: () => input.current?.focus(),
  });

  return (
    <div className={`field-box h-control w-72 rounded-full! px-3.5 ${className}`}>
      <Icon name="search" className="text-muted" />
      <input
        ref={input}
        type="text"
        role="searchbox"
        aria-label={label}
        placeholder={placeholder}
        autoComplete="off"
        spellCheck={false}
        value={value}
        className="h-full w-full"
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.preventDefault();
            event.stopPropagation();
            if (value) onChange("");
            else event.currentTarget.blur();
          }
          onKeyDown?.(event);
        }}
      />
      {value ? (
        <button
          type="button"
          aria-label="Clear search"
          className="-mr-2 grid size-6 shrink-0 place-items-center rounded-full text-muted hover:bg-hover hover:text-ink"
          onClick={() => {
            onChange("");
            input.current?.focus();
          }}
        >
          <Icon name="close" size={14} />
        </button>
      ) : (
        <Kbd>/</Kbd>
      )}
    </div>
  );
}
