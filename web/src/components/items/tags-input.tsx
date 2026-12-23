import { useCallback, useId, useRef, useState, type KeyboardEvent } from "react";
import { wrapIndex } from "../../lib/focus";
import { visibleText } from "../../lib/untrusted";
import { useFieldProps } from "../field";
import { Icon } from "../icon";
import { Popover } from "../popover";
import { commitTag, type Draft } from "./form-model";

type TagsInputProps = {
  draft: Draft;
  onChange: (draft: Draft) => void;
  /** Tags other items use. */
  known: string[];
};

/** Tags as chips, with the known ones offered while typing. Enter or a comma adds one. */
export function TagsInput({ draft, onChange, known }: TagsInputProps) {
  const id = useId();
  const field = useFieldProps();
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const close = useCallback(() => setOpen(false), []);

  const typed = draft.tagText.trim().toLowerCase();
  const offers = known
    .filter((tag) => !draft.tags.includes(tag) && tag.toLowerCase().includes(typed))
    .slice(0, 8);
  const shown = open && offers.length > 0;

  const add = (tag?: string) => {
    onChange(commitTag(draft, tag));
    setActive(-1);
  };

  const keyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step) {
      event.preventDefault();
      setOpen(true);
      setActive(wrapIndex(active, step, offers.length));
    } else if (event.key === "Enter" || event.key === ",") {
      const chosen = shown ? offers[active] : undefined;
      // With nothing to add, Enter saves the form.
      if (event.key === "Enter" && !chosen && !typed) return;
      event.preventDefault();
      add(chosen);
    } else if (event.key === "Escape" && shown) {
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
    } else if (event.key === "Backspace" && draft.tagText === "") {
      onChange({ ...draft, tags: draft.tags.slice(0, -1) });
    }
  };

  return (
    <>
      <div ref={box} className="field-box min-h-control flex-wrap px-2 py-1">
        {draft.tags.map((tag) => (
          <span
            key={tag}
            className="inline-flex h-6 max-w-full min-w-0 items-center gap-1 rounded-full bg-selected pr-1 pl-2.5 text-xs font-medium text-soft"
          >
            <span className="truncate">{visibleText(tag)}</span>
            <button
              type="button"
              aria-label={`Remove tag ${visibleText(tag)}`}
              onClick={() => {
                onChange({ ...draft, tags: draft.tags.filter((other) => other !== tag) });
                input.current?.focus();
              }}
              className="grid size-4.5 shrink-0 place-items-center rounded-full hover:bg-hover hover:text-ink"
            >
              <Icon name="close" size={12} />
            </button>
          </span>
        ))}
        <input
          {...field}
          ref={input}
          type="text"
          role="combobox"
          aria-expanded={shown}
          aria-controls={shown ? id : undefined}
          aria-activedescendant={shown && active >= 0 ? `${id}-${active}` : undefined}
          autoComplete="off"
          spellCheck={false}
          maxLength={50}
          value={draft.tagText}
          onChange={(event) => {
            onChange({ ...draft, tagText: event.target.value });
            setOpen(true);
            setActive(-1);
          }}
          onClick={() => setOpen(true)}
          onBlur={() => setOpen(false)}
          onKeyDown={keyDown}
          className="h-6 w-24 px-1"
        />
      </div>
      {shown && (
        <Popover
          id={id}
          role="listbox"
          aria-label="Known tags"
          anchor={box}
          matchWidth
          onDismiss={close}
          className="max-h-60 max-w-80 floating p-1"
        >
          {offers.map((tag, index) => (
            <div
              key={tag}
              id={`${id}-${index}`}
              role="option"
              aria-selected={index === active}
              onPointerDown={(event) => event.preventDefault()}
              onPointerMove={() => setActive(index)}
              onClick={() => add(tag)}
              className={`flex h-nav cursor-pointer items-center rounded-md px-2.5 ${index === active ? "bg-selected" : ""}`}
            >
              <span className="truncate">{visibleText(tag)}</span>
            </div>
          ))}
        </Popover>
      )}
    </>
  );
}
