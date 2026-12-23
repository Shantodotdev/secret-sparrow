import { useBlocker } from "@tanstack/react-router";
import { useRef, useState } from "react";
import { ConfirmDialog } from "./confirm-dialog";

/**
 * Asks before typed input is lost. A change of route asks by itself; other ways out go through
 * `guard`. Call `saved` when the input is stored, and render `dialog` once.
 */
export function useDiscardGuard(dirty: boolean) {
  const [leave, setLeave] = useState<{ go: () => void } | null>(null);
  // Read by the router outside of rendering.
  const unsaved = useRef(dirty);
  unsaved.current = dirty;

  const blocker = useBlocker({
    shouldBlockFn: ({ current, next }) =>
      unsaved.current &&
      (current.pathname !== next.pathname ||
        JSON.stringify(current.search) !== JSON.stringify(next.search)),
    withResolver: true,
    enableBeforeUnload: false,
  });

  const saved = () => {
    unsaved.current = false;
  };
  const guard = (go: () => void) => (unsaved.current ? setLeave({ go }) : go());

  const dialog = (
    <ConfirmDialog
      open={leave !== null || blocker.status === "blocked"}
      onClose={() => {
        setLeave(null);
        blocker.reset?.();
      }}
      title="Discard your changes?"
      confirmLabel="Discard"
      danger
      onConfirm={() => {
        saved();
        if (blocker.status === "blocked") blocker.proceed();
        else leave?.go();
      }}
    />
  );

  return { guard, saved, dialog };
}
