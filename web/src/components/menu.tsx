import {
  useCallback,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { typeaheadIndex, wrapIndex } from "../lib/focus";
import { usePresence } from "../lib/hooks";
import { Button, type ButtonProps } from "./button";
import { Icon, type IconName } from "./icon";
import { Popover, type Anchor, type Placement } from "./popover";

export type MenuItem =
  | {
      label: string;
      onSelect: () => void;
      icon?: IconName;
      shortcut?: string;
      danger?: boolean;
      disabled?: boolean;
    }
  | "separator";

type MenuListProps = {
  label: string;
  items: MenuItem[];
  anchor: Anchor;
  placement: Placement;
  closing: boolean;
  /** `restore` is false when the user pressed somewhere else. */
  onClose: (restore: boolean) => void;
};

function MenuList({ label, items, anchor, placement, closing, onClose }: MenuListProps) {
  const dismiss = useCallback(() => onClose(false), [onClose]);
  const buttons = (menu: HTMLElement) => [
    ...menu.querySelectorAll<HTMLButtonElement>("[role=menuitem]:not(:disabled)"),
  ];

  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const all = buttons(event.currentTarget);
    const current = all.indexOf(document.activeElement as HTMLButtonElement);
    let next: number | undefined;

    if (event.key === "ArrowDown") next = wrapIndex(current, 1, all.length);
    else if (event.key === "ArrowUp") next = wrapIndex(current, -1, all.length);
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = all.length - 1;
    else if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      event.stopPropagation();
      onClose(true);
      return;
    } else if (event.key.length === 1 && event.key !== " ") {
      const labels = all.map((button) => button.textContent ?? "");
      next = typeaheadIndex(labels, event.key, current);
    }

    if (next === undefined) return;
    event.preventDefault();
    event.stopPropagation();
    all[next]?.focus();
  };

  return (
    <Popover
      role="menu"
      aria-label={label}
      anchor={anchor}
      placement={placement}
      closing={closing}
      onDismiss={dismiss}
      onShown={(menu) => buttons(menu)[0]?.focus()}
      onKeyDown={keyDown}
      className="min-w-48 floating p-1"
    >
      {items.map((item, index) =>
        item === "separator" ? (
          <div key={index} role="separator" className="my-1 h-px bg-line-strong" />
        ) : (
          <button
            key={item.label}
            type="button"
            role="menuitem"
            tabIndex={-1}
            disabled={item.disabled}
            onPointerMove={(event) => event.currentTarget.focus()}
            onClick={() => {
              onClose(true);
              item.onSelect();
            }}
            className={`flex h-nav w-full items-center gap-2.5 rounded-md px-2.5 text-left whitespace-nowrap outline-none focus:bg-selected disabled:opacity-50 ${item.danger ? "text-red" : ""}`}
          >
            {item.icon && <Icon name={item.icon} className={item.danger ? "" : "text-muted"} />}
            <span className="flex-1">{item.label}</span>
            {item.shortcut && <span className="pl-6 text-xs text-muted">{item.shortcut}</span>}
          </button>
        ),
      )}
    </Popover>
  );
}

type MenuProps = {
  label: string;
  items: MenuItem[];
  /** The button that opens it. Defaults to a "more" icon button. */
  trigger?: {
    icon?: IconName;
    text?: string;
    variant?: ButtonProps["variant"];
    size?: "sm" | "md";
  };
  placement?: Placement;
};

/** A button that opens a list of actions. */
export function Menu({ label, items, trigger = {}, placement = "bottom-end" }: MenuProps) {
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const { present, closing } = usePresence(open, 140);
  const close = useCallback((restore: boolean) => {
    setOpen(false);
    if (restore) button.current?.focus();
  }, []);

  const shared = {
    ref: button,
    variant: trigger.variant ?? "ghost",
    size: trigger.size ?? "md",
    "aria-haspopup": "menu" as const,
    "aria-expanded": open,
    onClick: () => setOpen(!open),
  };

  return (
    <>
      {trigger.text ? (
        <Button {...shared} icon={trigger.icon}>
          {trigger.text}
        </Button>
      ) : (
        <Button {...shared} iconOnly icon={trigger.icon ?? "more"} label={label} />
      )}
      {present && (
        <MenuList
          label={label}
          items={items}
          anchor={button}
          placement={placement}
          closing={closing}
          onClose={close}
        />
      )}
    </>
  );
}

type ContextMenuProps = {
  label: string;
  items: MenuItem[];
  children: ReactNode;
  className?: string;
};

/** Gives its content a right-click menu, also opened by the menu key and Shift+F10. */
export function ContextMenu({ label, items, children, className }: ContextMenuProps) {
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const [open, setOpen] = useState(false);
  const { present, closing } = usePresence(open, 140);
  const from = useRef<HTMLElement | null>(null);
  const close = useCallback((restore: boolean) => {
    setOpen(false);
    if (restore) from.current?.focus();
  }, []);

  const show = (event: MouseEvent<HTMLDivElement>) => {
    event.preventDefault();
    const target = event.target as HTMLElement;
    const rect = target.getBoundingClientRect();
    from.current = document.activeElement as HTMLElement | null;
    // The keyboard gives no pointer position; open beside the focused element then.
    const byKeyboard = event.clientX === 0 && event.clientY === 0;
    setAt(
      byKeyboard ? { x: rect.left + 16, y: rect.bottom } : { x: event.clientX, y: event.clientY },
    );
    setOpen(true);
  };

  return (
    <div className={className} onContextMenu={show}>
      {children}
      {present && at && (
        <MenuList
          label={label}
          items={items}
          anchor={at}
          placement="bottom-start"
          closing={closing}
          onClose={close}
        />
      )}
    </div>
  );
}
