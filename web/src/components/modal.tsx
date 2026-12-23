import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { focusableIn, wrapIndex } from "../lib/focus";
import { useOverflow, usePresence } from "../lib/hooks";
import { modalStack } from "../lib/modal-stack";
import { Button } from "./button";

export type ModalProps = {
  open: boolean;
  onClose: () => void;
  /** Heading and accessible name. */
  title: string;
  /** Shows no heading; the title still names the dialog. */
  hideHeader?: boolean;
  /** Buttons at the bottom, the main one last. */
  footer?: ReactNode;
  size?: "sm" | "md" | "lg";
  /** Names what the body shows. A new value scrolls it back to the top. */
  contentKey?: string | null;
  /** Called while the end of the body is in view, also when everything fits. */
  onEndSeen?: () => void;
  children: ReactNode;
};

const WIDTHS = { sm: "max-w-100", md: "max-w-130", lg: "max-w-180" };
const EXIT_MS = 180;

/**
 * Keeps focus inside, closes on Esc, gives focus back on close and hides itself while a newer
 * dialog is open. A body that does not fit can be reached with Tab and scrolled with the keys.
 * Mark the control to focus first with `data-autofocus`.
 */
function Surface({
  open,
  onClose,
  title,
  hideHeader,
  footer,
  size = "md",
  contentKey,
  onEndSeen,
  children,
  drawer,
}: ModalProps & { drawer: boolean }) {
  const id = useId();
  const surface = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const { present, closing } = usePresence(open, EXIT_MS);
  const stack = modalStack.use();
  const covered = stack.length > 0 && stack.includes(id) && stack.at(-1) !== id;
  const [previous] = useState(() => ({ focus: null as HTMLElement | null }));

  useLayoutEffect(() => {
    if (body.current) body.current.scrollTop = 0;
  }, [contentKey]);
  const hidden = useOverflow(() => body.current, "y", onEndSeen);
  const overflows = hidden.before || hidden.after;

  useLayoutEffect(() => {
    if (!open) return;
    previous.focus = document.activeElement as HTMLElement | null;
    modalStack.set((all) => [...all, id]);

    return () => {
      modalStack.set((all) => all.filter((other) => other !== id));
      // Wait for the dialog below to show again before focus goes back into it.
      window.setTimeout(() => {
        if (previous.focus?.isConnected) previous.focus.focus({ preventScroll: true });
      });
    };
  }, [open, id, previous]);

  useEffect(() => {
    if (!present || closing || covered) return;
    const box = surface.current;
    if (!box || box.contains(document.activeElement)) return;

    const chosen =
      box.querySelector<HTMLElement>("[data-autofocus]") ??
      (body.current ? focusableIn(body.current)[0] : undefined);
    (chosen ?? box).focus({ preventScroll: true });
  }, [present, closing, covered]);

  if (!present) return null;

  const keyDown = (event: KeyboardEvent) => {
    // A dialog opened from inside this one sends its keys through here too.
    if (!surface.current?.contains(event.target as Node)) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
    }
    if (event.key !== "Tab") return;

    event.preventDefault();
    const controls = focusableIn(surface.current);
    const current = controls.indexOf(document.activeElement as HTMLElement);
    const next = wrapIndex(current, event.shiftKey ? -1 : 1, controls.length);
    (controls[next] ?? surface.current).focus();
  };

  return createPortal(
    <div
      className={`fixed inset-0 z-20 flex bg-scrim ${covered ? "invisible" : ""} ${closing ? "pointer-events-none animate-fade-out" : "animate-fade-in"} ${drawer ? "justify-end" : "items-start justify-center px-4 pt-[min(14vh,120px)] pb-4 [@media(max-height:560px)]:py-3"}`}
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) {
          event.preventDefault();
          onClose();
        }
      }}
    >
      <div
        ref={surface}
        role="dialog"
        aria-modal="true"
        aria-labelledby={id}
        tabIndex={-1}
        onKeyDown={keyDown}
        className={`flex min-h-0 w-full flex-col border-line-strong bg-panel outline-none ${
          drawer
            ? `h-full border-l shadow-float ${size === "lg" ? "max-w-180" : "max-w-130"} ${closing ? "animate-slide-out" : "animate-slide-in"}`
            : `max-h-full rounded-xl border shadow-float ${WIDTHS[size]} ${closing ? "animate-pop-out" : "animate-pop-in"}`
        }`}
      >
        <div className={hideHeader ? "sr-only" : "flex shrink-0 items-center gap-3 px-5 pt-4 pb-3"}>
          <h2 id={id} className="min-w-0 flex-1 truncate">
            {title}
          </h2>
          {!hideHeader && (
            <Button
              variant="ghost"
              size="sm"
              iconOnly
              icon="close"
              label="Close"
              className="-mr-1.5"
              onClick={onClose}
            />
          )}
        </div>
        <div className="relative flex min-h-0 flex-1 flex-col">
          <div
            ref={body}
            // Reachable by keyboard only when there is something to scroll to.
            tabIndex={overflows ? 0 : undefined}
            role={overflows ? "group" : undefined}
            aria-label={overflows ? `${title}, details` : undefined}
            className={`min-h-0 flex-1 overflow-y-auto -outline-offset-2! ${hideHeader ? "rounded-t-xl" : "px-5 pt-1 pb-5"}`}
          >
            {children}
          </div>
          {!drawer && hidden.after && (
            <div
              aria-hidden
              className="pointer-events-none absolute inset-x-0 bottom-0 z-10 h-10 bg-linear-to-t from-panel to-transparent"
            />
          )}
        </div>
        {footer && (
          <div className="flex shrink-0 flex-wrap justify-end gap-2 border-t border-line px-5 py-3.5 [@media(max-height:560px)]:py-2.5">
            {footer}
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}

/** A dialog in the middle of the window. */
export function Modal(props: ModalProps) {
  return <Surface {...props} drawer={false} />;
}

/** A panel that slides in from the right. */
export function Drawer(props: Omit<ModalProps, "size"> & { size?: "md" | "lg" }) {
  return <Surface {...props} drawer />;
}
