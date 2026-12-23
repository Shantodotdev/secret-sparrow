import { useCallback, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { typeaheadIndex, wrapIndex } from "../lib/focus";
import { usePresence } from "../lib/hooks";
import { useFieldProps } from "./field";
import { Icon, type IconName } from "./icon";
import { Popover } from "./popover";

export type SelectOption<Value extends string = string> = {
  value: Value;
  label: string;
  icon?: IconName;
  iconClassName?: string;
};

type SelectProps<Value extends string> = {
  /** Names the control. FilterSelect also shows it. */
  label: string;
  value: Value;
  options: SelectOption<Value>[];
  onChange: (value: Value) => void;
  placeholder?: string;
  disabled?: boolean;
  className?: string;
};

type ListboxProps<Value extends string> = SelectProps<Value> & {
  buttonClassName: string;
  children: (selected: SelectOption<Value> | undefined) => ReactNode;
};

/** The button and its own list of options, fully keyboard operated. */
function Listbox<Value extends string>({
  label,
  value,
  options,
  onChange,
  disabled,
  buttonClassName,
  children,
}: ListboxProps<Value>) {
  const id = useId();
  const field = useFieldProps();
  const trigger = useRef<HTMLButtonElement>(null);
  const typed = useRef({ text: "", at: 0 });
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const { present, closing } = usePresence(open, 140);
  const selected = options.findIndex((option) => option.value === value);
  const close = useCallback(() => setOpen(false), []);

  const show = (index: number) => {
    setActive(index);
    setOpen(true);
  };
  const choose = (index: number) => {
    const option = options[index];
    if (option) onChange(option.value);
    setOpen(false);
    trigger.current?.focus();
  };
  const highlight = (index: number) => {
    setActive(index);
    document.getElementById(`${id}-${index}`)?.scrollIntoView({ block: "nearest" });
  };

  const keyDown = (event: KeyboardEvent) => {
    const { key } = event;

    if (key.length === 1 && key !== " " && !event.ctrlKey && !event.metaKey) {
      const recent = event.timeStamp - typed.current.at < 700 ? typed.current.text : "";
      typed.current = { text: recent + key, at: event.timeStamp };
      const match = typeaheadIndex(
        options.map((option) => option.label),
        typed.current.text,
        open ? active : selected,
      );
      event.preventDefault();
      event.stopPropagation();
      if (match >= 0) (open ? highlight : show)(match);
      return;
    }

    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(key)) {
        event.preventDefault();
        show(Math.max(0, selected));
      }
      return;
    }

    if (key === "Tab") return setOpen(false);
    if (!["Escape", "Enter", " ", "ArrowDown", "ArrowUp", "Home", "End"].includes(key)) return;

    event.preventDefault();
    event.stopPropagation();
    if (key === "Escape") setOpen(false);
    else if (key === "Enter" || key === " ") choose(active);
    else if (key === "Home") highlight(0);
    else if (key === "End") highlight(options.length - 1);
    else highlight(wrapIndex(active, key === "ArrowDown" ? 1 : -1, options.length));
  };

  return (
    <>
      <button
        {...field}
        ref={trigger}
        type="button"
        role="combobox"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? `${id}-list` : undefined}
        aria-activedescendant={open && active >= 0 ? `${id}-${active}` : undefined}
        disabled={disabled}
        className={buttonClassName}
        onClick={() => (open ? setOpen(false) : show(Math.max(0, selected)))}
        onKeyDown={keyDown}
        onBlur={close}
      >
        {children(options[selected])}
      </button>
      {present && (
        <Popover
          id={`${id}-list`}
          role="listbox"
          aria-label={label}
          anchor={trigger}
          matchWidth
          closing={closing}
          onDismiss={close}
          onShown={() =>
            document.getElementById(`${id}-${active}`)?.scrollIntoView({ block: "nearest" })
          }
          className="max-h-72 max-w-80 floating p-1"
        >
          {options.map((option, index) => (
            <div
              key={option.value}
              id={`${id}-${index}`}
              role="option"
              aria-selected={index === selected}
              // Keep focus on the button, so the keyboard keeps working.
              onPointerDown={(event) => event.preventDefault()}
              onPointerMove={() => setActive(index)}
              onClick={() => choose(index)}
              className={`flex h-nav cursor-pointer items-center gap-2.5 rounded-md px-2.5 ${index === active ? "bg-selected" : ""}`}
            >
              {option.icon && (
                <Icon name={option.icon} className={option.iconClassName ?? "text-muted"} />
              )}
              <span className="min-w-0 flex-1 truncate">{option.label}</span>
              <Icon name="check" className={`text-link ${index === selected ? "" : "invisible"}`} />
            </div>
          ))}
        </Popover>
      )}
    </>
  );
}

/** A choice from a list, in a form. */
export function Select<Value extends string>(props: SelectProps<Value>) {
  return (
    <Listbox
      {...props}
      buttonClassName={`flex h-control w-full min-w-0 items-center gap-2.5 rounded-md border border-line-strong bg-field pr-2.5 pl-3 text-left transition-colors hover:border-line-hover disabled:opacity-50 aria-invalid:border-red aria-expanded:border-line-hover ${props.className ?? ""}`}
    >
      {(selected) => (
        <>
          {selected?.icon && (
            <Icon name={selected.icon} className={selected.iconClassName ?? "text-muted"} />
          )}
          <span className={`min-w-0 flex-1 truncate ${selected ? "" : "text-muted"}`}>
            {selected?.label ?? props.placeholder ?? "Choose"}
          </span>
          <Icon name="chevron-down" className="text-muted" />
        </>
      )}
    </Listbox>
  );
}

/** A toolbar filter such as "Status All". */
export function FilterSelect<Value extends string>(props: SelectProps<Value>) {
  return (
    <Listbox
      {...props}
      buttonClassName={`inline-flex h-control shrink-0 items-center gap-2 rounded-md border border-line-strong bg-panel pr-2.5 pl-3 text-sm transition-colors hover:border-line-hover hover:bg-hover disabled:opacity-50 aria-expanded:border-line-hover aria-expanded:bg-hover ${props.className ?? ""}`}
    >
      {(selected) => (
        <>
          <span className="font-medium">{props.label}</span>
          <span className="max-w-40 truncate text-muted">{selected?.label}</span>
          <Icon name="chevron-down" size={14} className="text-muted" />
        </>
      )}
    </Listbox>
  );
}
