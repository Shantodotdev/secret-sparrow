import { useEffect, useLayoutEffect, useRef, type HTMLAttributes, type RefObject } from "react";

export type Anchor = RefObject<HTMLElement | null> | { x: number; y: number };
export type Placement = "bottom-start" | "bottom-end" | "top" | "right";

type PopoverProps = HTMLAttributes<HTMLDivElement> & {
  anchor: Anchor;
  placement?: Placement;
  /** Makes the popover at least as wide as the anchor. */
  matchWidth?: boolean;
  /** Called on a press outside both the popover and its anchor, and when the window blurs. */
  onDismiss?: () => void;
  /** Called once it is on screen, which is when something inside can take focus. */
  onShown?: (element: HTMLDivElement) => void;
  closing?: boolean;
};

const EDGE = 8;
const GAP = 6;

function place(element: HTMLElement, anchor: Anchor, placement: Placement, matchWidth: boolean) {
  const rect =
    "current" in anchor
      ? anchor.current?.getBoundingClientRect()
      : new DOMRect(anchor.x, anchor.y, 0, 0);
  if (!rect) return;

  if (matchWidth) element.style.minWidth = `${rect.width}px`;
  element.style.maxHeight = "";

  const { innerWidth: width, innerHeight: height } = window;
  const size = { width: element.offsetWidth, height: element.offsetHeight };
  const below = height - rect.bottom - GAP - EDGE;
  const above = rect.top - GAP - EDGE;

  let left = rect.left;
  let top = rect.bottom + GAP;

  if (placement === "right") {
    left = rect.right + GAP + 4;
    top = rect.top + rect.height / 2 - size.height / 2;
  } else if (placement === "top" && size.height <= above) {
    left = rect.left + rect.width / 2 - size.width / 2;
    top = rect.top - GAP - size.height;
  } else {
    if (placement === "bottom-end") left = rect.right - size.width;
    if (placement === "top") left = rect.left + rect.width / 2 - size.width / 2;

    const opensAbove = size.height > below && above > below;
    const room = opensAbove ? above : below;
    element.style.maxHeight = `${Math.max(80, room)}px`;
    if (opensAbove) top = rect.top - GAP - Math.min(size.height, room);
  }

  element.style.left = `${Math.max(EDGE, Math.min(left, width - size.width - EDGE))}px`;
  element.style.top = `${Math.max(EDGE, Math.min(top, height - element.offsetHeight - EDGE))}px`;
}

/** A floating surface in the browser's top layer, so nothing around it can clip it. */
export function Popover({
  anchor,
  placement = "bottom-start",
  matchWidth = false,
  onDismiss,
  onShown,
  closing = false,
  className = "",
  children,
  ...rest
}: PopoverProps) {
  const element = useRef<HTMLDivElement>(null);
  const shown = useRef(onShown);
  shown.current = onShown;

  useLayoutEffect(() => {
    const popover = element.current;
    if (!popover) return;

    const position = () => place(popover, anchor, placement, matchWidth);
    popover.showPopover();
    position();
    shown.current?.(popover);

    const observer = new ResizeObserver(position);
    observer.observe(popover);
    window.addEventListener("resize", position);
    window.addEventListener("scroll", position, true);

    return () => {
      observer.disconnect();
      window.removeEventListener("resize", position);
      window.removeEventListener("scroll", position, true);
    };
  }, [anchor, placement, matchWidth]);

  useEffect(() => {
    if (!onDismiss) return;
    const press = (event: PointerEvent) => {
      const target = event.target as Node;
      const onAnchor = "current" in anchor && anchor.current?.contains(target);
      if (!element.current?.contains(target) && !onAnchor) onDismiss();
    };

    window.addEventListener("pointerdown", press, true);
    window.addEventListener("blur", onDismiss);
    return () => {
      window.removeEventListener("pointerdown", press, true);
      window.removeEventListener("blur", onDismiss);
    };
  }, [anchor, onDismiss]);

  return (
    <div
      {...rest}
      ref={element}
      popover="manual"
      className={`fixed inset-auto m-0 overflow-y-auto ${closing ? "pointer-events-none animate-pop-out" : "animate-pop-in"} ${className}`}
    >
      {children}
    </div>
  );
}
