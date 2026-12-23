import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Popover, type Placement } from "./popover";

type TooltipProps = {
  text: ReactNode;
  children: ReactNode;
  placement?: Placement;
  className?: string;
};

/** A short label shown on hover and on keyboard focus. */
export function Tooltip({ text, children, placement = "top", className = "" }: TooltipProps) {
  const id = useId();
  const anchor = useRef<HTMLSpanElement>(null);
  const timer = useRef(0);
  const [open, setOpen] = useState(false);

  const show = (delay: number) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOpen(true), delay);
  };
  const hide = () => {
    window.clearTimeout(timer.current);
    setOpen(false);
  };
  useEffect(() => () => window.clearTimeout(timer.current), []);

  return (
    <span
      ref={anchor}
      className={`inline-flex min-w-0 ${className}`}
      aria-describedby={open ? id : undefined}
      onPointerEnter={() => show(350)}
      onPointerLeave={hide}
      onPointerDown={hide}
      onFocus={(event) => event.target.matches(":focus-visible") && show(0)}
      onBlur={hide}
      onKeyDown={(event) => event.key === "Escape" && hide()}
    >
      {children}
      {open && (
        <Popover
          id={id}
          role="tooltip"
          anchor={anchor}
          placement={placement}
          className="pointer-events-none max-w-80 floating rounded-md! px-2.5 py-1.5 text-xs font-medium"
        >
          {text}
        </Popover>
      )}
    </span>
  );
}
