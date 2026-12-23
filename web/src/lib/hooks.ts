import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { unsavedDraft } from "./ui-state";

/** Keeps something mounted for `exitMs` after `open` turns false, to play its exit. */
export function usePresence(open: boolean, exitMs: number) {
  const [present, setPresent] = useState(open);
  if (open && !present) setPresent(true);

  useEffect(() => {
    if (open || !present) return;
    const timer = window.setTimeout(() => setPresent(false), exitMs);
    return () => window.clearTimeout(timer);
  }, [open, present, exitMs]);

  return { present, closing: present && !open };
}

/** Whether a CSS media query matches. */
export function useMediaQuery(query: string): boolean {
  return useSyncExternalStore(
    (changed) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", changed);
      return () => media.removeEventListener("change", changed);
    },
    () => window.matchMedia(query).matches,
  );
}

/**
 * Whether a split view has room for both sides. It holds still while a form has unsaved changes,
 * because switching between pane and drawer would build the form again and lose them.
 */
export function useSplitFits(): boolean {
  const fits = useMediaQuery("(min-width: 1100px)");
  const holding = unsavedDraft.use();
  const last = useRef(fits);
  if (!holding) last.current = fits;

  return last.current;
}

/** The time, updated every `ms` for as long as something asks. */
export function useNow(ms = 15_000): number {
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), ms);
    return () => window.clearInterval(timer);
  }, [ms]);

  return now;
}
